use super::{
    btn,
    data::{ScenarioDef, BROWSER_SCENARIOS, NORMAL_SCENARIOS},
    edit_multi, get_list_sel, lbl, listbox, set_list_items, set_multi_text,
    state::STATE,
};
use std::cell::Cell;
use windows_sys::Win32::Foundation::HWND;

const ID_BOUNDARIES: usize = 650;
const ID_FILTER_ALL: usize = 651;
const ID_FILTER_NORMAL: usize = 652;
const ID_FILTER_BROWSER: usize = 653;
const ID_LIST: usize = 654;
const ID_DETAIL: usize = 655;
const ID_OUTCOME_LBL: usize = 656;
const ID_OUTCOME_ALL: usize = 657;
const ID_OUTCOME_ALLOWED: usize = 658;
const ID_OUTCOME_REFUSED: usize = 659;
const ID_OUTCOME_CONTACT_LOSS: usize = 660;
const ID_FIXTURE_NOTICE: usize = 661;

pub const FIXTURE_ONLY_NOTICE: &str =
    "FIXTURE ONLY \u{2014} no real guest, browser, or network started";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeFilter {
    All,
    Allowed,
    Refused,
    ContactLoss,
}

impl OutcomeFilter {
    fn from_control_id(id: usize) -> Option<Self> {
        match id {
            ID_OUTCOME_ALL => Some(Self::All),
            ID_OUTCOME_ALLOWED => Some(Self::Allowed),
            ID_OUTCOME_REFUSED => Some(Self::Refused),
            ID_OUTCOME_CONTACT_LOSS => Some(Self::ContactLoss),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsolationBoundaryState {
    pub real_guest_started: bool,
    pub network_enabled: bool,
    pub live_browser_started: bool,
    pub outcome_label: &'static str,
}

thread_local! {
    static ISO_OUTCOME_FILTER: Cell<OutcomeFilter> = const { Cell::new(OutcomeFilter::All) };
}

pub fn scenario_outcome(s: &ScenarioDef) -> OutcomeFilter {
    match s.id {
        "normal-completion" | "browser-verified-flow" => OutcomeFilter::Allowed,
        "normal-mode-blocked"
        | "revoke-during-wait"
        | "browser-missing-backend"
        | "browser-consent-denied"
        | "browser-stop-before-dispatch"
        | "browser-pause-stop-before-dispatch"
        | "browser-pause-revoke-before-dispatch"
        | "browser-live-probe"
        | "browser-success-code-missing-readback" => OutcomeFilter::Refused,
        _ => OutcomeFilter::ContactLoss,
    }
}

pub fn boundary_state_for(s: &ScenarioDef) -> IsolationBoundaryState {
    let outcome_label = match scenario_outcome(s) {
        OutcomeFilter::Allowed => "Allowed (Fixture)",
        OutcomeFilter::Refused => "Refused (Fail-Closed)",
        OutcomeFilter::ContactLoss => "Contact-Loss (Fault/Stop)",
        OutcomeFilter::All => "All",
    };
    IsolationBoundaryState {
        real_guest_started: false,
        network_enabled: false,
        live_browser_started: false,
        outcome_label,
    }
}

pub(super) fn collect_scenarios(
    suite_filter: usize,
    outcome_filter: OutcomeFilter,
) -> Vec<&'static ScenarioDef> {
    let mut list = Vec::new();
    if suite_filter == 0 || suite_filter == 1 {
        for s in &NORMAL_SCENARIOS {
            if outcome_filter == OutcomeFilter::All || scenario_outcome(s) == outcome_filter {
                list.push(s);
            }
        }
    }
    if suite_filter == 0 || suite_filter == 2 {
        for s in &BROWSER_SCENARIOS {
            if outcome_filter == OutcomeFilter::All || scenario_outcome(s) == outcome_filter {
                list.push(s);
            }
        }
    }
    list
}

fn scenario_labels(list: &[&ScenarioDef]) -> Vec<String> {
    list.iter()
        .map(|s| {
            let b = boundary_state_for(s);
            format!(
                "[{} | {} | {}] {}",
                s.suite, s.category, b.outcome_label, s.title
            )
        })
        .collect()
}

fn format_detail(sc: Option<&&ScenarioDef>) -> String {
    let Some(s) = sc else {
        return format!(
            "{FIXTURE_ONLY_NOTICE}\n\n\
            No scenarios match the active suite and outcome filter.\n\
            Boundary Flags: real_guest_started=false | network_enabled=false | live_browser_started=false"
        );
    };
    let b = boundary_state_for(s);
    format!(
        "{FIXTURE_ONLY_NOTICE}\n\n\
        {}\nSuite: {} | Category: {} | Outcome: {}\nID: {}\n\
        Boundary Flags: real_guest_started={} | network_enabled={} | live_browser_started={}\n\n\
        {}\n\nIsolation Boundaries:\n\
        - Single-Target Grounding: Approved target count == 1; sibling controls verified unchanged.\n\
        - Explicit Session Consent: No browser dispatch without explicit consent.\n\
        - Fail-Closed Disconnects: Worker loss surfaces unknown/error state.\n\
        - Disconnected OS Guest: Headless guest VM/container isolation (stubbed).\n\n\
        Offline Scenario Runner CLI:\n\
          python -B -m apps.employee_preview --demo\n\
          python -B -m apps.employee_preview --scenario all --json\n\
          python -B -m apps.employee_preview --browser-fixture --scenario all --json",
        s.title,
        s.suite,
        s.category,
        b.outcome_label,
        s.id,
        b.real_guest_started,
        b.network_enabled,
        b.live_browser_started,
        s.note
    )
}

pub unsafe fn render(hwnd: HWND) {
    let (filter, sel_idx) = STATE.with(|s| {
        let st = s.borrow();
        (st.iso_filter, st.iso_selected_idx)
    });
    let outcome_filter = ISO_OUTCOME_FILTER.with(|f| f.get());
    let list = collect_scenarios(filter, outcome_filter);
    let idx = sel_idx.min(list.len().saturating_sub(1));
    let labels = scenario_labels(&list);
    let detail = format_detail(list.get(idx));
    super::isolation_cards::create(hwnd);
    super::isolation_cards::refresh(hwnd,filter,outcome_filter);

    lbl(
        hwnd,
        "Boundaries: Single-Target Grounding | Explicit Consent | Fail-Closed Disconnects | OS Guest (stubbed)",
        195,
        150,
        610,
        18,
        ID_BOUNDARIES,
    );
    lbl(
        hwnd,
        FIXTURE_ONLY_NOTICE,
        195,
        170,
        610,
        18,
        ID_FIXTURE_NOTICE,
    );

    btn(hwnd, "All (21)", 195, 194, 100, 24, ID_FILTER_ALL);
    btn(hwnd, "Normal Demo (5)", 301, 194, 125, 24, ID_FILTER_NORMAL);
    btn(
        hwnd,
        "Browser Fixture (16)",
        432,
        194,
        150,
        24,
        ID_FILTER_BROWSER,
    );

    lbl(hwnd, "Outcome:", 195, 227, 65, 18, ID_OUTCOME_LBL);
    btn(hwnd, "All Outcomes", 264, 224, 105, 24, ID_OUTCOME_ALL);
    btn(hwnd, "Allowed", 375, 224, 90, 24, ID_OUTCOME_ALLOWED);
    btn(hwnd, "Refused", 471, 224, 90, 24, ID_OUTCOME_REFUSED);
    btn(
        hwnd,
        "Contact-Loss",
        567,
        224,
        115,
        24,
        ID_OUTCOME_CONTACT_LOSS,
    );

    listbox(hwnd, 195, 256, 280, 258, ID_LIST, &labels, idx);
    edit_multi(hwnd, &detail, 485, 256, 320, 258, ID_DETAIL, true);
}

pub unsafe fn command(hwnd: HWND, id: usize) -> bool {
    if let Some(new_outcome) = OutcomeFilter::from_control_id(id) {
        ISO_OUTCOME_FILTER.with(|f| f.set(new_outcome));
        let suite_filter = STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.iso_selected_idx = 0;
            st.iso_filter
        });
        super::isolation_cards::refresh(hwnd,suite_filter,new_outcome);
        let list = collect_scenarios(suite_filter, new_outcome);
        let labels = scenario_labels(&list);
        let detail = format_detail(list.first());
        set_list_items(hwnd, ID_LIST, &labels, 0);
        set_multi_text(hwnd, ID_DETAIL, &detail);
        return true;
    }

    match id {
        ID_FILTER_ALL | ID_FILTER_NORMAL | ID_FILTER_BROWSER => {
            let new_filter = id - ID_FILTER_ALL;
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.iso_filter = new_filter;
                st.iso_selected_idx = 0;
            });
            let outcome_filter = ISO_OUTCOME_FILTER.with(|f| f.get());
            super::isolation_cards::refresh(hwnd,new_filter,outcome_filter);
            let list = collect_scenarios(new_filter, outcome_filter);
            let labels = scenario_labels(&list);
            let detail = format_detail(list.first());
            set_list_items(hwnd, ID_LIST, &labels, 0);
            set_multi_text(hwnd, ID_DETAIL, &detail);
            true
        }
        ID_LIST => {
            if let Some(sel) = get_list_sel(hwnd, ID_LIST) {
                let filter = STATE.with(|s| {
                    let mut st = s.borrow_mut();
                    if sel == st.iso_selected_idx {
                        return None;
                    }
                    st.iso_selected_idx = sel;
                    Some(st.iso_filter)
                });
                if let Some(f) = filter {
                    let outcome_filter = ISO_OUTCOME_FILTER.with(|of| of.get());
                    let list = collect_scenarios(f, outcome_filter);
                    let detail = format_detail(list.get(sel));
                    set_multi_text(hwnd, ID_DETAIL, &detail);
                }
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_ids_stay_within_reserved_isolation_range() {
        let ids = [
            ID_BOUNDARIES,
            ID_FILTER_ALL,
            ID_FILTER_NORMAL,
            ID_FILTER_BROWSER,
            ID_LIST,
            ID_DETAIL,
            ID_OUTCOME_LBL,
            ID_OUTCOME_ALL,
            ID_OUTCOME_ALLOWED,
            ID_OUTCOME_REFUSED,
            ID_OUTCOME_CONTACT_LOSS,
            ID_FIXTURE_NOTICE,
        ];
        for id in ids {
            assert!((650..=699).contains(&id), "ID {id} outside 650..=699");
        }
    }

    #[test]
    fn outcome_filters_partition_all_21_scenarios_and_update_details() {
        let all = collect_scenarios(0, OutcomeFilter::All);
        let allowed = collect_scenarios(0, OutcomeFilter::Allowed);
        let refused = collect_scenarios(0, OutcomeFilter::Refused);
        let contact_loss = collect_scenarios(0, OutcomeFilter::ContactLoss);

        assert_eq!(all.len(), 21);
        assert_eq!(allowed.len() + refused.len() + contact_loss.len(), 21);
        assert!(!allowed.is_empty());
        assert!(!refused.is_empty());
        assert!(!contact_loss.is_empty());

        let allowed_detail = format_detail(allowed.first());
        assert!(allowed_detail.contains(FIXTURE_ONLY_NOTICE));
        assert!(allowed_detail.contains("Outcome: Allowed (Fixture)"));

        let refused_detail = format_detail(refused.first());
        assert!(refused_detail.contains("Outcome: Refused (Fail-Closed)"));

        let cl_detail = format_detail(contact_loss.first());
        assert!(cl_detail.contains("Outcome: Contact-Loss (Fault/Stop)"));
    }

    #[test]
    fn negative_invariant_never_claims_real_guest_browser_or_network() {
        for suite in [0, 1, 2] {
            for outcome in [
                OutcomeFilter::All,
                OutcomeFilter::Allowed,
                OutcomeFilter::Refused,
                OutcomeFilter::ContactLoss,
            ] {
                let list = collect_scenarios(suite, outcome);
                for sc in &list {
                    let b = boundary_state_for(sc);
                    assert!(!b.real_guest_started, "real_guest_started must be false");
                    assert!(!b.network_enabled, "network_enabled must be false");
                    assert!(
                        !b.live_browser_started,
                        "live_browser_started must be false"
                    );
                    let detail = format_detail(Some(sc));
                    assert!(detail.contains(FIXTURE_ONLY_NOTICE));
                    assert!(detail.contains("real_guest_started=false"));
                    assert!(detail.contains("network_enabled=false"));
                    assert!(detail.contains("live_browser_started=false"));
                }
            }
        }
    }
}
