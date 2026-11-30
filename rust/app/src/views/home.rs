use super::{
    btn, combo,
    data::{build_offline_chat_reply, pick_greeting, sanitize_display_name, AGENTS},
    edit_line, edit_multi, get_combo_sel, get_text, lbl, render as render_view, set_enabled,
    set_multi_text, set_text,
    state::{save_prefs, ChatEntry, STATE},
};
use windows_sys::Win32::Foundation::HWND;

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
const ID_SAMPLE_RECEIPT: usize = 422;
const ID_CHAT_BOUNDARY: usize = 423;
const ID_HOME_SUMMARY: usize = 424;
const ID_JUMP_CREW: usize = 425;
const SAMPLE_RECEIPT: &str = r#"{
  "simulated": true,
  "status": "stop_requested",
  "initial_queued": 2,
  "dispatches": ["first"],
  "completed": null
}"#;

unsafe fn show_name_editor(hwnd: HWND, editing: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDlgItem, ShowWindow, SW_HIDE, SW_SHOW};
    for (id, show) in [
        (ID_SUBTITLE, !editing),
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
        let agent = AGENTS
            .get(st.chat_agent_index)
            .map(|a| a.name)
            .unwrap_or("Coder");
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
            agent: reply.agent,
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
        let idx = st.chat_agent_index.min(AGENTS.len() - 1);
        (
            g,
            sub,
            idx,
            AGENTS[idx].starters,
            format_chat_log(&st.prefs.chat_history),
            st.chat_last_suggested_view,
        )
    });

    lbl(hwnd, &greeting, 195, 150, 410, 20, ID_GREETING);
    btn(hwnd, "Edit name", 608, 150, 82, 24, ID_EDIT_NAME);
    btn(hwnd, "New Greeting", 695, 150, 110, 24, ID_REFRESH_GREETING);
    lbl(hwnd, subtitle, 195, 174, 610, 18, ID_SUBTITLE);
    edit_line(hwnd, "", 195, 174, 375, 22, ID_NAME_INPUT);
    btn(hwnd, "Save", 576, 174, 72, 22, ID_SAVE_NAME);
    btn(hwnd, "Cancel", 654, 174, 72, 22, ID_CANCEL_NAME);
    show_name_editor(hwnd, false);

    let agent_names: Vec<&str> = AGENTS.iter().map(|a| a.name).collect();
    combo(
        hwnd,
        195,
        198,
        120,
        140,
        ID_AGENT_COMBO,
        &agent_names,
        agent_idx,
    );
    btn(hwnd, starters[0], 325, 198, 480, 24, ID_CHIP_1);
    btn(hwnd, starters[1], 195, 226, 300, 24, ID_CHIP_2);
    btn(hwnd, starters[2], 505, 226, 300, 24, ID_CHIP_3);

    lbl(
        hwnd,
        "Simulated offline chat; no live model or network.",
        195,
        255,
        430,
        18,
        ID_CHAT_BOUNDARY,
    );
    btn(
        hwnd,
        "Sample Stop receipt",
        648,
        253,
        157,
        22,
        ID_SAMPLE_RECEIPT,
    );
    edit_multi(hwnd, &log_text, 195, 280, 610, 116, ID_CHAT_LOG, true);
    lbl(hwnd, "Crew Runs: simulation | Readiness: local checks | Models: pinned QAT\r\nIsolation: fixtures | Portable: command preview | Skills: local drafts", 195, 402, 485, 36, ID_HOME_SUMMARY);
    btn(hwnd, "Crew Runs", 692, 405, 113, 25, ID_JUMP_CREW);

    edit_line(hwnd, "", 195, 450, 420, 24, ID_PROMPT_INPUT);
    btn(hwnd, "Send", 622, 450, 75, 24, ID_SEND_BTN);
    btn(hwnd, "Clear", 703, 450, 102, 24, ID_CLEAR_BTN);

    btn(hwnd, "Open Suggested", 195, 482, 115, 26, ID_JUMP_SUGGESTED);
    set_enabled(hwnd, ID_JUMP_SUGGESTED, suggested.is_some());
    btn(hwnd, "Readiness", 316, 482, 78, 26, ID_JUMP_READINESS);
    btn(hwnd, "Models", 400, 482, 70, 26, ID_JUMP_MODELS);
    btn(hwnd, "Skills", 476, 482, 65, 26, ID_JUMP_SKILLS);
    btn(hwnd, "Isolation", 547, 482, 75, 26, ID_JUMP_ISOLATION);
    btn(hwnd, "Portable", 628, 482, 75, 26, ID_JUMP_PORTABLE);
    btn(hwnd, "Settings", 709, 482, 96, 26, ID_JUMP_SETTINGS);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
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
            if let Ok(projection) = pw_receipt::parse_and_project_receipt(SAMPLE_RECEIPT) {
                set_multi_text(
                    hwnd,
                    ID_CHAT_LOG,
                    &format!(
                        "Sample only — not a receipt from your session.\n{}\n\n{SAMPLE_RECEIPT}",
                        projection.summary
                    ),
                );
            }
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
                    if sel < AGENTS.len() && sel != st.chat_agent_index {
                        st.chat_agent_index = sel;
                        true
                    } else {
                        false
                    }
                });
                if changed {
                    let starters = AGENTS[sel].starters;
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
                AGENTS[st.chat_agent_index.min(AGENTS.len() - 1)].starters[idx]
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
