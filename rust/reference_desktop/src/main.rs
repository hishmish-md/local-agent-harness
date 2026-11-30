#![cfg_attr(
    all(not(debug_assertions), not(feature = "qa")),
    windows_subsystem = "windows"
)]

mod backend;
#[allow(dead_code)]
#[path = "../../app/src/flow.rs"]
mod flow;
#[allow(dead_code)]
#[path = "../../app/src/qat.rs"]
mod qat;
#[allow(dead_code)]
#[path = "../../app/src/receipt_file.rs"]
mod receipt_file;
#[path = "../../app/src/trace.rs"]
mod trace;

use backend::Backend;
use crew_reference_desktop::assets::{route, VerifiedUi, ENTRY};
use pw_lifecycle::native_stop::StopAck;
use std::{
    error::Error,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use webview2_com::{
    take_pwstr,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_22, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
    },
    WebResourceRequestedEventHandler,
};
use windows::{
    core::{w, Interface, HSTRING, PWSTR},
    Win32::UI::Shell::SHCreateMemStream,
};
use wry::{
    NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

const RECEIPT_PAGE: &str = "https://crew.local/sample-stop-receipt.html";
const BROWSER_ARGS: &str = concat!(
    "--disable-background-networking --disable-component-update --disable-sync ",
    "--disable-extensions --disable-domain-reliability --disable-breakpad --no-proxy-server ",
    "--host-resolver-rules=\"MAP * ~NOTFOUND\""
);

enum AppEvent {
    Intent(String),
    Generated(usize, Result<String, &'static str>),
}

fn check_local_dir(path: &Path) -> io::Result<()> {
    if !qat::local_disk(path)
        || path.components().any(|part| {
            matches!(
                part,
                std::path::Component::ParentDir | std::path::Component::CurDir
            )
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected an absolute local directory",
        ));
    }
    for entry in path.ancestors() {
        match fs::symlink_metadata(entry) {
            Ok(meta) if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Directory or ancestor is not a regular local directory",
                ));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

fn config() -> Result<(PathBuf, String), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut profile = None;
    let mut port = None;
    while let Some(arg) = args.next() {
        if arg == "--profile" && profile.is_none() {
            profile = Some(PathBuf::from(args.next().ok_or("Missing profile path")?));
        } else if cfg!(feature = "qa") && arg == "--qa-port" && port.is_none() {
            let value = args.next().ok_or("Missing QA port")?;
            let value = value.to_str().ok_or("Invalid QA port")?.parse::<u16>()?;
            if value < 1024 {
                return Err("Invalid QA port".into());
            }
            port = Some(value);
        } else {
            return Err("Unknown or repeated option".into());
        }
    }
    let profile = match profile {
        Some(path) => path,
        None => {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing local app data folder")?)
                .join("CrewReferenceDesktop")
        }
    };
    check_local_dir(&profile)?;
    fs::create_dir_all(&profile)?;
    check_local_dir(&profile)?;
    let mut browser_args = BROWSER_ARGS.to_owned();
    if let Some(port) = port {
        browser_args.push_str(&format!(
            " --force-device-scale-factor=1 --remote-debugging-address=127.0.0.1 --remote-debugging-port={port}"
        ));
    }
    // Clear WebView2 environment overrides before creating any browser threads.
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("WEBVIEW2_")
        {
            std::env::remove_var(key);
        }
    }
    Ok((profile, browser_args))
}

fn install_resources(webview: &WebView, ui: VerifiedUi) -> windows::core::Result<()> {
    let core = webview.webview();
    let env = webview.environment();
    let extended: ICoreWebView2_22 = core.cast()?;
    let mut token = 0;
    // Register the catch-all handler before navigating or exposing the view.
    unsafe {
        core.Settings()?.SetAreHostObjectsAllowed(false)?;
        core.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()); };
            // Assign a refusal first so failed parsing or response creation cannot fall through.
            let empty = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
            let blocked = env.CreateWebResourceResponse(&empty, 404, w!("Not Found"), w!("Cache-Control: no-store"))?;
            args.SetResponse(&blocked)?;
            let request = args.Request()?;
            let mut raw = PWSTR::null();
            request.Method(&mut raw)?;
            if take_pwstr(raw) != "GET" { return Ok(()); }
            let mut raw = PWSTR::null();
            request.Uri(&mut raw)?;
            let Some(asset) = route(&take_pwstr(raw)) else { return Ok(()); };
            let stream = SHCreateMemStream(Some(ui.bytes(asset))).ok_or_else(windows::core::Error::from_thread)?;
            let headers = HSTRING::from(format!("Content-Type: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff", asset.mime()));
            let response = env.CreateWebResourceResponse(&stream, 200, w!("OK"), &headers)?;
            args.SetResponse(&response)
        })), &mut token)?;
        extended.AddWebResourceRequestedFilterWithRequestSourceKinds(
            w!("*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
    }
    Ok(())
}

fn publish(view: &WebView, backend: &Backend, saved: bool) {
    let mut projection = backend.view();
    projection["receiptSaved"] = saved.into();
    let _ = view.evaluate_script(&format!(
        "window.dispatchEvent(new CustomEvent('crew-local-view', {{detail: {projection}}}))"
    ));
}

fn save_receipt(profile: &Path, name: &str, receipt: &serde_json::Value) -> bool {
    if check_local_dir(profile).is_err() {
        return false;
    }
    let path = profile.join(name);
    let saved = receipt_file::save_new(&path, receipt).is_ok()
        && receipt_file::read(&path).is_ok()
        && fs::read(&path)
            .ok()
            .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
            .as_ref()
            == Some(receipt);
    trace::event(if saved {
        "receipt_saved_and_verified"
    } else {
        "receipt_save_failed"
    });
    saved
}

fn run() -> Result<(), Box<dyn Error>> {
    let exe = std::env::current_exe()?;
    let ui_dir = exe.parent().ok_or("No executable directory")?.join("ui");
    check_local_dir(&ui_dir)?;
    let ui = VerifiedUi::load(&ui_dir)?;
    let (profile, browser_args) = config()?;
    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Crew — Build 23 Reference Desktop")
        .with_inner_size(LogicalSize::new(1200, 825))
        .with_min_inner_size(LogicalSize::new(320, 375))
        .with_visible(false)
        .build(&event_loop)?;
    let proxy = event_loop.create_proxy();
    let from_web = proxy.clone();
    let mut context = WebContext::new(Some(profile.join("webview")));
    check_local_dir(&profile.join("webview"))?;
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_visible(false)
        .with_clipboard(true)
        .with_devtools(false)
        .with_background_color((17, 18, 22, 255))
        .with_additional_browser_args(browser_args)
        .with_navigation_handler(|url| url == ENTRY || url == RECEIPT_PAGE || url == "about:blank")
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_initialization_script(include_str!("operator.js"))
        .with_ipc_handler(move |request| {
            if request.uri() == ENTRY && request.body().len() <= 1024 {
                let _ = from_web.send_event(AppEvent::Intent(request.into_body()));
            }
        })
        .build(&window)?;
    install_resources(&webview, ui)?;
    webview.load_url(ENTRY)?;
    window.set_visible(true);
    webview.set_visible(true)?;

    let mut backend = Backend::new();
    let mut pending_ack: Option<(Instant, StopAck)> = None;
    let mut saved = false;
    event_loop.run(move |event, _, control| {
        let _keep_window = &window;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                qat::cancel();
                let _ = webview.set_visible(false);
                *control = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(AppEvent::Intent(body)) => {
                let before = backend.view();
                if let Some(generation) = backend.on_action(&body) {
                    trace::event("generation_requested");
                    let result_proxy = proxy.clone();
                    if std::thread::Builder::new()
                        .name("crew-local-qat".into())
                        .spawn(move || {
                            let result = qat::generate();
                            let _ =
                                result_proxy.send_event(AppEvent::Generated(generation, result));
                        })
                        .is_err()
                    {
                        backend.on_result(generation, Err("worker_start_failed"));
                    }
                }
                let after = backend.view();
                if after["status"] != before["status"] {
                    match after["status"].as_str() {
                        Some("started") => trace::event("dispatch_first"),
                        Some("stop_requested") => {
                            trace::event("stop_requested");
                            saved = save_receipt(
                                &profile,
                                "stop-requested.json",
                                &after["lastReceipt"],
                            );
                            pending_ack = backend.fixture_stop_token().and_then(|token| {
                                let ack = StopAck::new(
                                    token.run_id,
                                    token.request_id,
                                    token.contact_epoch,
                                )
                                .ok()?;
                                Some((Instant::now() + Duration::from_millis(4500), ack))
                            });
                        }
                        Some("dispatched") => {
                            trace::event("dispatch_second");
                            saved =
                                save_receipt(&profile, "last-receipt.json", &after["lastReceipt"]);
                        }
                        _ => {}
                    }
                }
                publish(&webview, &backend, saved);
            }
            Event::UserEvent(AppEvent::Generated(generation, result)) => {
                backend.on_result(generation, result);
                if backend.view()["status"] == "preview" {
                    trace::event("preview_ready");
                }
                publish(&webview, &backend, saved);
            }
            _ => {}
        }
        if pending_ack
            .as_ref()
            .is_some_and(|(deadline, _)| Instant::now() >= *deadline)
            && pending_ack
                .take()
                .is_some_and(|(_, ack)| backend.confirm_fixture_stop(&ack))
        {
            trace::event("fixture_stop_confirmed");
            saved = save_receipt(
                &profile,
                "last-receipt.json",
                &backend.view()["lastReceipt"],
            );
            publish(&webview, &backend, saved);
        }
        *control = pending_ack
            .as_ref()
            .map_or(ControlFlow::Wait, |(deadline, _)| {
                ControlFlow::WaitUntil(*deadline)
            });
    });
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Crew desktop refused startup: {error}");
        std::process::exit(1);
    }
}
