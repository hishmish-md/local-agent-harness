//! Native controls for the canonical Crew Runs well and companion dock.
mod card;
mod layout;

pub(crate) use card::draw;
pub(crate) use layout::arrange;

use super::{btn, edit_multi, get_text, lbl, set_multi_text, set_text, timed_demo, to_crlf};
use pw_roster::SessionState;
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{GetDlgCtrlID, GetDlgItem, GetParent, SendMessageW, MSG, WM_KEYDOWN},
};

const NOTICE: usize = 920;
const RUN_TITLE: usize = 921;
const FIRST_SEAT: usize = 922;
const ACTIVITY: usize = 926;
const PAGE_TITLE: usize = 927;
const EVIDENCE_TITLE: usize = 928;
const ACTIVITY_TITLE: usize = 929;
const FIRST_FIXTURE: usize = 930;
const PRIMARY: usize = 936;
const LOSS: usize = 937;
const LOG: usize = 938;
const EVIDENCE: usize = 939;
const LOG_TITLE: usize = 940;
const FIXTURE_TITLE: usize = 941;
const RUN_STATUS: usize = 942;
const PROMPT: usize = 943;
const FIXTURE_STATUS: usize = 944;
const NAMES: [&str; 4] = ["Coder", "Chief", "Researcher", "Auditor"];

// Standard Win32 focus/enabled APIs. Keep the existing windows-sys feature set.
#[link(name = "user32")]
extern "system" {
    fn EnableWindow(hwnd: HWND, enabled: BOOL) -> BOOL;
    fn IsWindowEnabled(hwnd: HWND) -> BOOL;
    fn GetFocus() -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
}

unsafe fn child(hwnd: HWND, id: usize) -> HWND {
    GetDlgItem(hwnd, id as i32)
}

unsafe fn text(hwnd: HWND, id: usize, content: &str, multiline: bool) {
    let rendered = if multiline {
        to_crlf(content)
    } else {
        content.to_owned()
    };
    if get_text(hwnd, id) != rendered {
        if multiline {
            set_multi_text(hwnd, id, content);
        } else {
            set_text(hwnd, id, content);
        }
    }
}

pub(crate) unsafe fn refresh(hwnd: HWND) {
    if child(hwnd, PAGE_TITLE).is_null() {
        return;
    }
    let state = timed_demo::crew_snapshot();
    for (i, name) in NAMES.iter().enumerate() {
        let selected = if i == state.selected {
            " · Selected"
        } else {
            ""
        };
        text(
            hwnd,
            FIRST_SEAT + i,
            &format!("{name}{selected}\n{}", state.statuses[i]),
            false,
        );
    }
    text(hwnd, RUN_TITLE, state.title, false);
    text(
        hwnd,
        RUN_STATUS,
        &format!(
            "{}  /  {}  ·  {}",
            state.identifier, NAMES[state.selected], state.statuses[state.selected]
        ),
        false,
    );
    text(hwnd, PROMPT, state.prompt, false);
    text(hwnd, ACTIVITY, &state.activity, true);
    text(hwnd, LOG, &state.events, true);
    text(hwnd, EVIDENCE, &state.evidence, true);
    let fixture =
        crate::operator::agent_run(state.selected).map_or("No controller run", |(badge, _)| badge);
    text(hwnd, FIXTURE_STATUS, fixture, false);
    let action = match state.state {
        SessionState::Running => "Stop demo run",
        SessionState::Pending => "Stop requested…",
        SessionState::Lost => "Contact lost",
        _ => "Start demo run",
    };
    text(hwnd, PRIMARY, action, false);
    let primary = child(hwnd, PRIMARY);
    let loss = child(hwnd, LOSS);
    let primary_enabled = !matches!(state.state, SessionState::Pending | SessionState::Lost);
    let loss_enabled = state.state.is_connected_active();
    let focus = GetFocus();
    // Never leave focus on a newly disabled action or steal focus from another pane.
    if (focus == primary && !primary_enabled) || (focus == loss && !loss_enabled) {
        SetFocus(child(hwnd, FIRST_SEAT + state.selected));
    }
    for (control, enabled) in [(primary, primary_enabled), (loss, loss_enabled)] {
        if (IsWindowEnabled(control) != 0) != enabled {
            EnableWindow(control, i32::from(enabled));
        }
    }
}

pub(super) unsafe fn render(hwnd: HWND) {
    // Shared view ownership destroys these HWNDs on navigation. Crew layout
    // places them without rebuilding the controls, preserving text/focus.
    for (id, caption) in [
        (PAGE_TITLE, "Crew Runs"),
        (
            NOTICE,
            "Offline simulation  ·  Switching seats never starts or transfers a run",
        ),
    ] {
        lbl(hwnd, caption, 195, 150, 100, 20, id);
    }
    for (i, name) in NAMES.iter().enumerate() {
        btn(hwnd, name, 195, 150, 100, 40, FIRST_SEAT + i);
    }
    for (id, caption) in [
        (RUN_TITLE, ""),
        (RUN_STATUS, ""),
        (PROMPT, ""),
    ] {
        lbl(hwnd, caption, 195, 150, 100, 20, id);
    }
    btn(hwnd, "Start demo run", 195, 150, 100, 28, PRIMARY);
    btn(hwnd, "Simulate contact loss", 195, 150, 100, 28, LOSS);
    use super::isolation_cards::{pane, Font};
    lbl(hwnd, "Activity", 195, 150, 100, 20, ACTIVITY_TITLE);
    pane(edit_multi(hwnd, "", 195, 150, 100, 60, ACTIVITY, true), Font::Body);
    lbl(hwnd, "Event log", 195, 150, 100, 20, LOG_TITLE);
    pane(edit_multi(hwnd, "", 195, 150, 100, 60, LOG, true), Font::Body);
    lbl(
        hwnd,
        "Simulated run evidence",
        195,
        150,
        100,
        20,
        EVIDENCE_TITLE,
    );
    pane(edit_multi(hwnd, "", 195, 150, 100, 60, EVIDENCE, true), Font::Body);

    for id in [ACTIVITY_TITLE, LOG_TITLE, EVIDENCE_TITLE] {
        SendMessageW(child(hwnd, id), windows_sys::Win32::UI::WindowsAndMessaging::WM_SETFONT,
            super::isolation_cards::font(Font::Title) as _, 0);
    }

    // Existing controller QA path, visibly separate from the timed demo.
    lbl(
        hwnd,
        "Controller fixture controls (separate)",
        195,
        150,
        100,
        20,
        FIXTURE_TITLE,
    );
    lbl(hwnd, "", 195, 150, 100, 20, FIXTURE_STATUS);
    for (i, label) in [
        "Fixture loss",
        "Reconnect",
        "Old ACK",
        "Fresh ACK",
        "Report 0",
        "Report 1",
    ]
    .iter()
    .enumerate()
    {
        btn(hwnd, label, 195, 150, 100, 26, FIRST_FIXTURE + i);
    }
    refresh(hwnd);
}

pub(super) unsafe fn command(hwnd: HWND, id: usize) -> bool {
    let control = child(hwnd, id);
    if control.is_null() || IsWindowEnabled(control) == 0 {
        return false;
    }
    match id {
        FIRST_SEAT..=925 => {
            let index = id - FIRST_SEAT;
            timed_demo::select(index);crate::roster::sync(hwnd,index);
            crate::operator::select_agent(index);
        }
        FIRST_FIXTURE..=935 => {
            crate::operator::fixture_contact(id);
        }
        PRIMARY | LOSS => timed_demo::act(id == LOSS),
        _ => return false,
    }
    refresh(hwnd);
    true
}

/// Enter activates the focused Crew button (Space is native BUTTON handling).
/// In particular do not route Enter from a read-only pane to a default action.
pub(crate) unsafe fn activate_enter(hwnd: HWND, message: &MSG) -> bool {
    if message.message != WM_KEYDOWN || message.wParam != 13 || child(hwnd, PAGE_TITLE).is_null() {
        return false;
    }
    let focus = GetFocus();
    if focus.is_null() || GetParent(focus) != hwnd {
        return false;
    }
    let id = GetDlgCtrlID(focus) as usize;
    if matches!(id, FIRST_SEAT..=925 | FIRST_FIXTURE..=935 | PRIMARY | LOSS)
        && IsWindowEnabled(focus) != 0
    {
        if message.lParam & (1 << 30) == 0 {
            SendMessageW(focus, 0x00F5, 0, 0); // BM_CLICK; do not re-trigger on key repeat.
        }
        true
    } else {
        false
    }
}
