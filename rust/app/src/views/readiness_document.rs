//! Read-only Build 23 document backed by the same fixture data as the inspector.
use super::{
    data::*,
    isolation_cards::{font, Font},
    *,
};
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
pub unsafe fn make_host(parent: HWND) {
    let class=crate::w("CrewReadinessViewport"); let inst=windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
    let wc=WNDCLASSW{lpfnWndProc:Some(viewport_proc),hInstance:inst,lpszClassName:class.as_ptr(),hCursor:LoadCursorW(std::ptr::null_mut(),IDC_ARROW),..Default::default()}; RegisterClassW(&wc);
    super::create_ctrl(parent,"CrewReadinessViewport","Readiness document",WS_CLIPSIBLINGS,WS_EX_CONTROLPARENT,195,150,1,1,497);
}
unsafe extern "system" fn viewport_proc(h: HWND,m:u32,w:usize,l:isize)->isize {
    match m {
      WM_COMMAND if l!=0 && (GetParent(l as HWND)==h || (GetDlgCtrlID(h)==497 && GetParent(l as HWND)==GetDlgItem(h,496))) && GetDlgCtrlID(l as HWND)==(w&65535) as i32 => SendMessageW(GetParent(h),m,w,l),
      WM_DRAWITEM|WM_CTLCOLORSTATIC|WM_CTLCOLOREDIT|WM_CTLCOLORLISTBOX|WM_CTLCOLORBTN|WM_MOUSEWHEEL =>SendMessageW(GetParent(h),m,w,l),
      WM_ERASEBKGND=>1,
      WM_PAINT=>{use windows_sys::Win32::Graphics::Gdi::*;let mut ps=PAINTSTRUCT::default();let dc=BeginPaint(h,&mut ps);if GetDlgCtrlID(h)==496 {SetDCBrushColor(dc,if crate::chrome::high_contrast(){GetSysColor(COLOR_WINDOW)}else{crate::chrome::CANVAS});FillRect(dc,&ps.rcPaint,GetStockObject(DC_BRUSH));}else{crate::native_layout::paint_readiness(h,dc);}EndPaint(h,&ps);0},
      _=>DefWindowProcW(h,m,w,l)
    }
}
pub unsafe fn create(parent: HWND) {
    make_host(parent);
    // The six filter buttons keep their native HWNDs; the group moves as one.
    super::create_ctrl(parent,"CrewReadinessViewport","Capability filters",WS_CLIPCHILDREN|WS_CLIPSIBLINGS,WS_EX_CONTROLPARENT|WS_EX_COMPOSITED,195,150,1,1,496);
    let static_card =
        |id, text: &str| create_ctrl(parent, "STATIC", &text.replace('&', "&&"), 13, 0, 195, 150, 300, 180, id);
    for (id, text, f) in [
        (458, "Readiness && Capabilities", Font::Heading),
        (
            459,
            "Truthful offline readiness checks, capability inventory, and milestone gates.",
            Font::Body,
        ),
    ] {
        let h = lbl(parent, text, 195, 150, 400, 32, id);
        SendMessageW(h, WM_SETFONT, font(f) as _, 0);
    }
    for (i, item) in READINESS_ITEMS.iter().enumerate() {
        static_card(
            460 + i,
            &format!(
                "{}\n{}\n{}\n{}\n{}",
                item.title, item.status_tag, item.fixed_text, item.tester_note, item.state_code
            ),
        );
    }
    let data: serde_json::Value =
        serde_json::from_str(&readiness_fixture_meta_json()).expect("static readiness metadata");
    let keys = [
        "ticketId",
        "fixtureId",
        "offline",
        "demoOnly",
        "productionRuntimeReady",
        "consentGranted",
        "dispatchAllowed",
    ];
    let metadata = format!(
        "{{\n{}\n}}",
        keys.iter()
            .map(|key| format!("  \"{}\": {}", key, data[*key]))
            .collect::<Vec<_>>()
            .join(",\n")
    );
    static_card(464, &format!("Offline First-Run Inert Fixture\n{metadata}"));
    for (i, label) in [
        "All",
        "Connected",
        "Demo",
        "CLI",
        "In progress",
        "Unavailable",
    ]
    .iter()
    .enumerate()
    {
        btn(parent, label, 195, 150, 75, 30, 465 + i);
    }
    for (i, cap) in CAPABILITY_INVENTORY.iter().enumerate() {
        static_card(
            471 + i,
            &format!(
                "{}\n{}\n{} · {}\n{}",
                cap.title, cap.status_label, cap.group, cap.repo_path, cap.summary
            ),
        );
    }
    for (i, g) in MILESTONE_GATES.iter().enumerate() {
        static_card(
            487 + i,
            &format!(
                "{}. {}\n{}\nOwner: {}\n{}",
                g.order, g.name, g.status, g.owner, g.notes
            ),
        );
    }
    create_ctrl(
        parent,
        "SCROLLBAR",
        "Readiness scroll",
        SBS_VERT as _,
        0,
        195,
        150,
        16,
        100,
        498,
    );
}
