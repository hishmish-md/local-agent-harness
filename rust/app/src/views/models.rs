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

pub(crate) unsafe fn refresh_runtime_status(hwnd: HWND) {
    set_text(hwnd, ID_STATUS_LBL, crate::qat::status_line());
}

pub unsafe fn render(hwnd: HWND) {
    let (pin, mode_idx, manifest, result) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.model_result.is_empty() {
            st.model_result = run_check(&st.model_pin, &st.model_manifest, st.model_sim_index);
        }
        (
            st.model_pin.clone(),
            st.model_sim_index,
            st.model_manifest.clone(),
            st.model_result.clone(),
        )
    });

    lbl(
        hwnd,
        crate::qat::status_line(),
        195,
        150,
        610,
        18,
        ID_STATUS_LBL,
    );
    lbl(hwnd, "SHA-256 Pin:", 195, 177, 85, 18, ID_LBL_PIN);
    edit_line(hwnd, &pin, 285, 174, 330, 22, ID_PIN_EDIT);
    lbl(hwnd, "Mode:", 622, 177, 40, 18, ID_LBL_MODE);
    combo(hwnd, 665, 174, 140, 110, ID_MODE_COMBO, &MODES, mode_idx);

    lbl(hwnd, "Manifest JSON:", 195, 204, 120, 18, ID_LBL_MANIFEST);
    btn(
        hwnd,
        "Check Manifest Policy",
        480,
        202,
        165,
        24,
        ID_CHECK_BTN,
    );
    btn(hwnd, "Reset Sample", 655, 202, 150, 24, ID_SAMPLE_BTN);

    lbl(hwnd, "Release Manifest Pin: policy check only; no file verification.\r\nEmbedded Gemma: pinned QAT GGUF; see live runtime status above.\r\nBrowser Network Isolation: fixture only; no browser runtime started.", 195, 231, 610, 52, ID_BOUNDARIES);
    edit_multi(hwnd, &manifest, 195, 288, 610, 94, ID_MANIFEST_EDIT, false);
    edit_multi(hwnd, &result, 195, 388, 610, 125, ID_RESULT_EDIT, true);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    match id {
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
            set_multi_text(hwnd, ID_RESULT_EDIT, &out);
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
                    set_multi_text(hwnd, ID_RESULT_EDIT, &out);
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
            set_multi_text(hwnd, ID_MANIFEST_EDIT, &sample_manifest);
            set_multi_text(hwnd, ID_RESULT_EDIT, &out);
            true
        }
        _ => false,
    }
}
