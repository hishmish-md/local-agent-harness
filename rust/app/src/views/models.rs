#[path = "models_guidance.rs"]
pub mod guidance;
#[path = "models_recovery.rs"]
pub mod recovery;

use super::{
    btn, combo, data::validate_manifest_policy, edit_line, edit_multi, get_combo_sel, get_text,
    lbl, set_combo_sel, set_multi_text, set_text, state::STATE,
};
use serde_json::json;
use windows_sys::Win32::Foundation::HWND;

const ID_STATUS_LBL: usize = 600;
const ID_LBL_PIN: usize = 601;
const ID_PIN_EDIT: usize = 602;
const ID_LBL_MODE: usize = 603;
const ID_MODE_COMBO: usize = 604;
const ID_LBL_MANIFEST: usize = 605;
const ID_MANIFEST_EDIT: usize = 606;
const ID_CHECK_BTN: usize = 607;
const ID_SAMPLE_BTN: usize = 608;
const ID_RESULT_EDIT: usize = 609;

const MODES: [&str; 3] = ["offline", "simulated", "live-blocked"];
const ID_BOUNDARIES: usize = 610;
const ID_READINESS_BTN: usize = 611;
const ID_CANCEL_BTN: usize = 612;

thread_local! {
    static COORD: std::cell::RefCell<recovery::ProbeCoordinator> =
        std::cell::RefCell::new(recovery::ProbeCoordinator::default());
}

fn run_check(pin: &str, manifest: &str, mode_idx: usize) -> String {
    let mode = MODES.get(mode_idx).copied().unwrap_or("offline");
    let res = validate_manifest_policy(pin, manifest, mode != "offline");
    let mut lines = Vec::new();
    lines.push(if res.ok {
        format!("Result: policy_shape_ok ({})", res.code)
    } else {
        format!("Result: {}", res.code)
    });
    lines.push(res.reason);
    if mode == "live-blocked" {
        lines.push("Live mode remains blocked in the offline workbench.".into());
    }
    if let Some(parsed) = res.parsed_manifest {
        lines.push(format!(
            "\nParsed Manifest:\n{}",
            serde_json::to_string_pretty(&parsed).unwrap_or_default()
        ));
    }
    lines.push("\nOffline Startup Check CLI:".into());
    lines.push("  python -B -m workstreams.inference.model_startup_check --help".into());
    lines.push("  python -B -m apps.employee_preview --scenario normal-mode-blocked --json".into());
    lines.join("\n")
}

/// Project the existing diagnostic result without reserializing its manifest.
unsafe fn present_result(hwnd: HWND, full: &str) {
    let body = full.rsplit_once("\n\nOffline Startup Check CLI:\n").map_or(full, |(text, _)| text);
    let (guidance, manifest) = body.rsplit_once("\n\nParsed Manifest:\n").unwrap_or((body, ""));
    set_multi_text(hwnd, ID_RESULT_EDIT, guidance);
    set_multi_text(hwnd, 628, manifest);
    // A new diagnostic code can require a wider edit. During initial render the
    // first registered layout follows automatically; later results arrive live.
    if !windows_sys::Win32::UI::WindowsAndMessaging::GetDlgItem(hwnd,620).is_null() {
        crate::native_layout::apply(hwnd,crate::RAIL_COLLAPSED.get());
    }
}

fn current_fp(pin: &str, manifest: &str, mode_idx: usize) -> String {
    let mode = MODES.get(mode_idx).copied().unwrap_or("offline");
    guidance::ReadinessTracker::fingerprint(pin, manifest, mode)
}

pub(crate) unsafe fn refresh_runtime_status(hwnd: HWND) {
    let status = COORD.with(|c| c.borrow().status_label());
    set_text(hwnd, ID_STATUS_LBL, status);
}

pub(crate) fn on_view_close() { COORD.with(|c| c.borrow_mut().on_view_close()); }

pub(crate) unsafe fn poll_probe(hwnd: HWND) {
    let done = COORD.with(|c| {
        let mut co = c.borrow_mut();
        if co.poll_completed() { Some((co.status_label(), co.summary_text())) } else { None }
    });
    if let Some((status, summary)) = done {
        let (pin, manifest, mode_idx) = STATE.with(|s| {
            let st = s.borrow();
            (st.model_pin.clone(), st.model_manifest.clone(), st.model_sim_index)
        });
        let out = format!("{summary}\n\n{}", run_check(&pin, &manifest, mode_idx));
        STATE.with(|s| s.borrow_mut().model_result = out.clone());
        set_text(hwnd, ID_STATUS_LBL, status);
        present_result(hwnd, &out);
    }
}

pub unsafe fn render(hwnd: HWND) {
    let (pin, mode_idx, manifest, result) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.model_result.is_empty() {
            st.model_result = run_check(&st.model_pin, &st.model_manifest, st.model_sim_index);
        }
        (st.model_pin.clone(), st.model_sim_index, st.model_manifest.clone(), st.model_result.clone())
    });
    let fp = current_fp(&pin, &manifest, mode_idx);
    let status = COORD.with(|c| {
        let mut co = c.borrow_mut();
        co.on_view_open();
        co.on_input_changed(&fp);
        co.status_label()
    });
    lbl(hwnd, status, 195, 150, 610, 36, ID_STATUS_LBL);
    lbl(hwnd, "SHA-256 Pin:", 195, 188, 116, 22, ID_LBL_PIN);
    edit_line(hwnd, &pin, 310, 185, 272, 25, ID_PIN_EDIT);
    lbl(hwnd, "Mode:", 590, 188, 64, 22, ID_LBL_MODE);
    combo(hwnd, 656, 185, 149, 110, ID_MODE_COMBO, &MODES, mode_idx);
    btn(hwnd, "Check readiness", 195, 215, 153, 28, ID_READINESS_BTN);
    btn(hwnd, "Cancel check", 353, 215, 128, 28, ID_CANCEL_BTN);
    btn(hwnd, "Check Manifest Policy", 486, 215, 184, 28, ID_CHECK_BTN);
    btn(hwnd, "Reset Sample", 675, 215, 130, 28, ID_SAMPLE_BTN);

    for (id,x,title,badge) in [(ID_BOUNDARIES,195,"Release Manifest Pin","Fail-closed"),(613,400,"Embedded Gemma Runtime","Local QAT probe"),(614,605,"Browser Network Isolation","Fixture only")] {
        lbl(hwnd,title,x,249,195,36,id); lbl(hwnd,badge,x,285,194,22,if id==610{615}else{id+3});
    }
    super::create_ctrl(hwnd, "SCROLLBAR", "Models document scroll",
        (windows_sys::Win32::UI::WindowsAndMessaging::SBS_VERT as u32) | windows_sys::Win32::UI::WindowsAndMessaging::WS_TABSTOP,
        0, 195, 150, 16, 100, 629);
    use super::isolation_cards::{pane, Font};
    lbl(hwnd,"Models",195,275,80,16,622);
    for (id,x,text) in [(623,195,"Policy shape only; file identity is not verified."),(624,400,"Use Check readiness for the local runtime status."),(625,605,"Offline fixture; no browser session started.")] {lbl(hwnd,text,x,276,196,24,id);}
    lbl(hwnd, "Manifest JSON", 195, 313, 203, 22, ID_LBL_MANIFEST);
    pane(edit_multi(hwnd, &manifest, 195, 336, 204, 74, ID_MANIFEST_EDIT, false), Font::Code);
    lbl(hwnd, "Policy diagnostics", 409, 313, 193, 22, 626);
    pane(edit_multi(hwnd, "", 409, 336, 193, 74, ID_RESULT_EDIT, true), Font::Body);
    lbl(hwnd, "Parsed manifest", 612, 313, 193, 22, 627);
    pane(edit_multi(hwnd, "", 612, 336, 193, 74, 628, true), Font::Code);
    present_result(hwnd, &result);
    lbl(hwnd,"Offline Startup Check CLI",195,418,610,24,619);
    let commands = ["python -B -m workstreams.inference.model_startup_check --help", "python -B -m apps.employee_preview --scenario normal-mode-blocked --json"].join("\n");
    pane(edit_multi(hwnd, &commands, 195, 444, 610, 71, 620, true), Font::Code);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        ID_READINESS_BTN => {
            let pin = get_text(hwnd, ID_PIN_EDIT);
            let manifest = get_text(hwnd, ID_MANIFEST_EDIT);
            let mode_idx = get_combo_sel(hwnd, ID_MODE_COMBO).unwrap_or(0);
            let mode = MODES.get(mode_idx).copied().unwrap_or("offline");
            let fp = current_fp(&pin, &manifest, mode_idx);
            let policy_ok = validate_manifest_policy(&pin, &manifest, mode != "offline").ok;
            STATE.with(|s| { let mut st = s.borrow_mut(); st.model_pin = pin; st.model_manifest = manifest; st.model_sim_index = mode_idx; });
            if COORD.with(|c| c.borrow_mut().spawn_local_probe(&fp, mode, policy_ok)) {
                refresh_runtime_status(hwnd);
            }
            true
        }
        ID_CANCEL_BTN => {
            if COORD.with(|c| c.borrow_mut().cancel_active()) {
                refresh_runtime_status(hwnd);
            }
            true
        }
        ID_PIN_EDIT | ID_MANIFEST_EDIT => {
            let fp = current_fp(&get_text(hwnd, ID_PIN_EDIT), &get_text(hwnd, ID_MANIFEST_EDIT), get_combo_sel(hwnd, ID_MODE_COMBO).unwrap_or(0));
            if COORD.with(|c| c.borrow_mut().on_input_changed(&fp)) { refresh_runtime_status(hwnd); }
            true
        }
        ID_CHECK_BTN => {
            let pin = get_text(hwnd, ID_PIN_EDIT);
            let manifest = get_text(hwnd, ID_MANIFEST_EDIT);
            let mode_idx = get_combo_sel(hwnd, ID_MODE_COMBO).unwrap_or(0);
            let out = run_check(&pin, &manifest, mode_idx);
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.model_pin = pin;
                st.model_manifest = manifest;
                st.model_sim_index = mode_idx;
                st.model_result = out.clone();
            });
            present_result(hwnd, &out);
            true
        }
        ID_MODE_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_MODE_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel != st.model_sim_index {
                        st.model_sim_index = sel;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let pin = get_text(hwnd, ID_PIN_EDIT);
                    let manifest = get_text(hwnd, ID_MANIFEST_EDIT);
                    let out = run_check(&pin, &manifest, sel);
                    STATE.with(|s| {
                        let mut st = s.borrow_mut();
                        st.model_pin = pin;
                        st.model_manifest = manifest;
                        st.model_result = out.clone();
                    });
                    let fp = current_fp(&get_text(hwnd, ID_PIN_EDIT), &get_text(hwnd, ID_MANIFEST_EDIT), sel);
                    COORD.with(|c| { c.borrow_mut().on_input_changed(&fp); });
                    refresh_runtime_status(hwnd);
                    present_result(hwnd, &out);
                }
            }
            true
        }
        ID_SAMPLE_BTN => {
            let sample_pin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
            let sample_manifest = serde_json::to_string_pretty(&json!({
                "file": "gemma-e2b-q4.gguf",
                "sha256": sample_pin,
                "size_bytes": 1024
            }))
            .unwrap_or_default();
            let out = run_check(sample_pin, &sample_manifest, 0);
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.model_pin = sample_pin.into();
                st.model_manifest = sample_manifest.clone();
                st.model_sim_index = 0;
                st.model_result = out.clone();
            });
            set_text(hwnd, ID_PIN_EDIT, sample_pin);
            set_combo_sel(hwnd, ID_MODE_COMBO, 0);
            let fp = current_fp(sample_pin, &sample_manifest, 0);
            COORD.with(|c| { c.borrow_mut().on_input_changed(&fp); });
            refresh_runtime_status(hwnd);
            set_multi_text(hwnd, ID_MANIFEST_EDIT, &sample_manifest);
            present_result(hwnd, &out);
            true
        }
        _ => false,
    }
}
