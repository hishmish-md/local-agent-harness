pub(super) mod tab_exit;

use super::{
    btn, combo,
    data::{build_offline_chat_reply, pick_greeting, sanitize_display_name, AGENTS},
    edit_line, edit_multi, get_combo_sel, get_text, lbl, set_enabled, set_multi_text, set_text,
    state::{save_prefs, ChatEntry, STATE},
};
use crate::home_surface::{font, Font, CARDS};
use crate::planner_ui::{
    self, CMD_ADD_AGENT, CMD_ASSIGN_TASK, CMD_EDIT_AGENT, CMD_EDIT_TASK, CMD_TODAY_TASKS, CMD_TOGGLE_TASK_DONE,
};
use crate::show_view as render_view;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID_GREETING: usize = 400;
const ID_SUBTITLE: usize = 401;
const ID_REFRESH_GREETING: usize = 402;
const ID_AGENT_COMBO: usize = 403;
const ID_CHIP_1: usize = 404;
const ID_CHIP_2: usize = 405;
const ID_CHIP_3: usize = 406;
const ID_CHAT_LOG: usize = 407;
const ID_PROMPT_INPUT: usize = 408;
const ID_SEND_BTN: usize = 409;
const ID_CLEAR_BTN: usize = 410;
const ID_JUMP_SUGGESTED: usize = 411;
const ID_JUMP_READINESS: usize = 412;
const ID_JUMP_MODELS: usize = 413;
const ID_JUMP_SKILLS: usize = 414;
const ID_JUMP_ISOLATION: usize = 415;
const ID_JUMP_PORTABLE: usize = 416;
const ID_JUMP_SETTINGS: usize = 417;
const ID_EDIT_NAME: usize = 418;
const ID_NAME_INPUT: usize = 419;
const ID_SAVE_NAME: usize = 420;
const ID_CANCEL_NAME: usize = 421;
const ID_SAMPLE_RECEIPT: usize = crate::receipt_view::SAMPLE_BUTTON;
const ID_CHAT_BOUNDARY: usize = 423;
const ID_HOME_SUMMARY: usize = 424;
const ID_JUMP_CREW: usize = 425;

const PLANNER: [(usize, &str); 6] = [
    (CMD_ADD_AGENT, "Add agent"),
    (CMD_TODAY_TASKS, "Today's tasks"),
    (CMD_EDIT_AGENT, "Edit latest agent"),
    (CMD_EDIT_TASK, "Edit latest task"),
    (CMD_ASSIGN_TASK, "Assign task"),
    (CMD_TOGGLE_TASK_DONE, "Complete or reopen latest task"),
];

pub(crate) unsafe fn refresh_agents(hwnd:HWND) {
    let rows=crate::roster::entries();for id in [403,754]{let h=GetDlgItem(hwnd,id); if h.is_null(){continue;}
    let n=STATE.with(|s|{let s=s.borrow();if id==403{s.chat_agent_index}else{crate::roster::preference_index(&s.prefs.default_agent)}});
    SendMessageW(h,CB_RESETCONTENT,0,0);for (_,name) in &rows {SendMessageW(h,CB_ADDSTRING,0,crate::w(name).as_ptr() as _);}SendMessageW(h,CB_SETCURSEL,n,0);} if !GetDlgItem(hwnd,429).is_null(){refresh_planner(hwnd);}
}
unsafe fn refresh_planner(hwnd: HWND) {
    let state = planner_ui::store::load_or_default(&planner_ui::store::default_profile_path());
    let agents = state.as_ref().is_ok_and(|s| !s.agents.is_empty());
    let tasks = state.as_ref().is_ok_and(|s| !s.tasks.is_empty());
    for (id, enabled) in [
        (429, state.is_ok()),
        (430, state.is_ok()),
        (431, agents),
        (432, tasks),
        (433, tasks && agents),
        (434, tasks),
    ] {
        set_enabled(hwnd, id, enabled);
    }
}

unsafe fn show_name_editor(hwnd: HWND, editing: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDlgItem, ShowWindow, SW_HIDE, SW_SHOW};
    for (id, show) in [
        (428, editing),
        (ID_NAME_INPUT, editing),
        (ID_SAVE_NAME, editing),
        (ID_CANCEL_NAME, editing),
    ] {
        ShowWindow(
            GetDlgItem(hwnd, id as i32),
            if show { SW_SHOW } else { SW_HIDE },
        );
    }
}

fn format_chat_log(history: &[ChatEntry]) -> String {
    if history.is_empty() {
        return "Offline simulated chat ready. Messages are deterministic and stay in local storage; no live LLM or network calls are active.".into();
    }
    let mut out = Vec::new();
    for e in history {
        if e.role == "user" {
            out.push(format!("[You -> {}]\n{}", e.agent, e.text));
        } else {
            let mut block = format!("[{} | Simulated offline]\n{}", e.agent, e.text);
            if !e.suggested_commands.is_empty() {
                block.push_str("\nCommands:");
                for c in &e.suggested_commands {
                    block.push_str(&format!("\n  > {}", c));
                }
            }
            out.push(block);
        }
    }
    out.join("\n\n")
}

fn submit_prompt(hwnd: HWND, raw: &str) {
    let text = raw.trim();
    if text.is_empty() {
        return;
    }
    let (log_text, suggested) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let rows=crate::roster::entries();let agent=rows.get(st.chat_agent_index).map_or("Coder",|r|r.1.as_str());
        st.prefs.chat_history.push(ChatEntry {
            role: "user".into(),
            agent: agent.into(),
            text: text.into(),
            suggested_view: None,
            suggested_commands: Vec::new(),
        });
        let reply = build_offline_chat_reply(agent, text);
        st.chat_last_suggested_view = reply.suggested_view;
        st.prefs.chat_history.push(ChatEntry {
            role: "agent".into(),
            agent: agent.into(),
            text: reply.text,
            suggested_view: reply.suggested_view,
            suggested_commands: reply
                .suggested_commands
                .iter()
                .map(|c| (*c).into())
                .collect(),
        });
        if st.prefs.chat_history.len() > 60 {
            let drop_n = st.prefs.chat_history.len() - 60;
            st.prefs.chat_history.drain(..drop_n);
        }
        save_prefs(&st.prefs);
        (
            format_chat_log(&st.prefs.chat_history),
            st.chat_last_suggested_view,
        )
    });
    unsafe {
        set_multi_text(hwnd, ID_CHAT_LOG, &log_text);
        set_enabled(hwnd, ID_JUMP_SUGGESTED, suggested.is_some());
    }
}

pub unsafe fn render(hwnd: HWND) {
    let (greeting, subtitle, agent_idx, starters, log_text, suggested) = STATE.with(|s| {
        let st = s.borrow();
        let (g, sub) = pick_greeting(&st.prefs.display_name, st.greeting_seed);
        let idx = st.chat_agent_index;
        (
            g,
            sub,
            idx,
            AGENTS.get(idx).unwrap_or(&AGENTS[0]).starters,
            format_chat_log(&st.prefs.chat_history),
            st.chat_last_suggested_view,
        )
    });

    // Home has its own scrollable layout. Keep the actual controls as direct
    // children, so dialog navigation, accessibility and operator IDs survive.
    let label = |id, text: &str| lbl(hwnd, text, 195, 150, 200, 30, id);
    let button = |id, text: &str| btn(hwnd, text, 195, 150, 140, 32, id);
    label(ID_GREETING, &greeting);
    button(ID_EDIT_NAME, "Edit name");
    button(ID_REFRESH_GREETING, "Shuffle greeting");
    label(428, "Display name");
    let name = STATE.with(|s| s.borrow().prefs.display_name.clone());
    edit_line(hwnd, &name, 195, 150, 200, 28, ID_NAME_INPUT);
    button(ID_SAVE_NAME, "Save");
    button(ID_CANCEL_NAME, "Cancel");
    button(ID_SAMPLE_RECEIPT, "View sample Stop receipt");
    label(
        ID_HOME_SUMMARY,
        "Read-only offline example, not this session.",
    );
    // The canonical landing page paints the populated name form by default.
    label(ID_SUBTITLE, subtitle);
    label(435, "Planner");
    button(436,"Planner tools");
    for (i, (_, caption)) in PLANNER.iter().enumerate() {
        button(429 + i, caption);
    }
    refresh_planner(hwnd);
    label(426, "Agent");
    let entries=crate::roster::entries(); let names: Vec<_> = entries.iter().map(|a|a.1.as_str()).collect();
    combo(hwnd, 195, 150, 120, 140, ID_AGENT_COMBO, &names, agent_idx);
    label(ID_CHAT_BOUNDARY, "Simulated offline");
    button(ID_CLEAR_BTN, "Clear chat");
    tab_exit::install(edit_multi(
        hwnd,
        &log_text,
        195,
        150,
        300,
        50,
        ID_CHAT_LOG,
        true,
    ));
    for (i, starter) in starters.iter().enumerate() {
        button(ID_CHIP_1 + i, starter);
    }
    label(427, "Ask the offline simulated agent…");
    let prompt = super::create_ctrl(
        hwnd,
        "EDIT",
        "",
        WS_TABSTOP | WS_BORDER | super::ES_MULTILINE | super::ES_AUTOVSCROLL,
        0,
        195,
        150,
        300,
        44,
        ID_PROMPT_INPUT,
    );
    tab_exit::install(prompt);
    button(ID_SEND_BTN, "Send offline");
    for card in CARDS {
        button(
            card.id,
            &format!(
                "{} — {}. {} {}",
                card.title, card.status, card.body, card.action
            ),
        );
    }
    button(ID_JUMP_SUGGESTED, "Open suggested view");
    button(ID_JUMP_SETTINGS, "Settings");
    set_enabled(hwnd, ID_JUMP_SUGGESTED, suggested.is_some());
    super::create_ctrl(
        hwnd,
        "SCROLLBAR",
        "Home scroll",
        SBS_VERT as u32,
        0,
        195,
        150,
        16,
        100,
        448,
    );
    for id in 400..=435 {
        let child = GetDlgItem(hwnd, id);
        if !child.is_null() {
            SendMessageW(
                child,
                WM_SETFONT,
                font(if id == 400 { Font::Hero } else { Font::Body }) as _,
                0,
            );
        }
    }
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        436 => { crate::native_layout::open_planner(hwnd); true }
        429..=434 => {
            planner_ui::handle_command(hwnd, PLANNER[id - 429].0);
            refresh_planner(hwnd);
            true
        }
        ID_EDIT_NAME => {
            let name = STATE.with(|s| s.borrow().prefs.display_name.clone());
            set_text(hwnd, ID_NAME_INPUT, &name);
            show_name_editor(hwnd, true);
            true
        }
        ID_SAVE_NAME => {
            let raw = get_text(hwnd, ID_NAME_INPUT);
            let (greeting, subtitle) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.prefs.display_name = sanitize_display_name(&raw);
                save_prefs(&st.prefs);
                pick_greeting(&st.prefs.display_name, st.greeting_seed)
            });
            set_text(hwnd, ID_GREETING, &greeting);
            set_text(hwnd, ID_SUBTITLE, subtitle);
            show_name_editor(hwnd, false);
            true
        }
        ID_CANCEL_NAME => {
            show_name_editor(hwnd, false);
            true
        }
        ID_SAMPLE_RECEIPT => {
            crate::receipt_view::show_sample(hwnd);
            true
        }
        ID_JUMP_CREW => {
            render_view(hwnd, 1);
            true
        }
        ID_REFRESH_GREETING => {
            let (g, sub) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.greeting_seed = st.greeting_seed.wrapping_add(1);
                pick_greeting(&st.prefs.display_name, st.greeting_seed)
            });
            set_text(hwnd, ID_GREETING, &g);
            set_text(hwnd, ID_SUBTITLE, sub);
            true
        }
        ID_AGENT_COMBO => {
            if let Some(sel) = get_combo_sel(hwnd, ID_AGENT_COMBO) {
                let changed = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel < crate::roster::entries().len() && sel != st.chat_agent_index {
                        st.chat_agent_index = sel;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let starters = AGENTS.get(sel).unwrap_or(&AGENTS[0]).starters;
                    set_text(hwnd, ID_CHIP_1, starters[0]);
                    set_text(hwnd, ID_CHIP_2, starters[1]);
                    set_text(hwnd, ID_CHIP_3, starters[2]);
                }
            }
            true
        }
        ID_CHIP_1 | ID_CHIP_2 | ID_CHIP_3 => {
            let idx = id - ID_CHIP_1;
            let starter = STATE.with(|s| {
                let st = s.borrow();
                AGENTS.get(st.chat_agent_index).unwrap_or(&AGENTS[0]).starters[idx]
            });
            submit_prompt(hwnd, starter);
            true
        }
        ID_SEND_BTN => {
            let raw = get_text(hwnd, ID_PROMPT_INPUT);
            set_text(hwnd, ID_PROMPT_INPUT, "");
            submit_prompt(hwnd, &raw);
            true
        }
        ID_CLEAR_BTN => {
            let log_text = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.prefs.chat_history.clear();
                st.chat_last_suggested_view = None;
                save_prefs(&st.prefs);
                format_chat_log(&st.prefs.chat_history)
            });
            set_multi_text(hwnd, ID_CHAT_LOG, &log_text);
            set_enabled(hwnd, ID_JUMP_SUGGESTED, false);
            true
        }
        ID_JUMP_SUGGESTED => {
            let target = STATE.with(|s| s.borrow().chat_last_suggested_view);
            if let Some(v) = target {
                render_view(hwnd, v);
            }
            true
        }
        ID_JUMP_READINESS => {
            render_view(hwnd, 2);
            true
        }
        ID_JUMP_MODELS => {
            render_view(hwnd, 5);
            true
        }
        ID_JUMP_SKILLS => {
            render_view(hwnd, 3);
            true
        }
        ID_JUMP_ISOLATION => {
            render_view(hwnd, 6);
            true
        }
        ID_JUMP_PORTABLE => {
            render_view(hwnd, 7);
            true
        }
        ID_JUMP_SETTINGS => {
            render_view(hwnd, 8);
            true
        }
        _ => false,
    }
}