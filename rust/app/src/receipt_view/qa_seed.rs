//! QA-only entry: drive the real GUI without installing or invoking a model.
use super::*;

#[test]
#[ignore = "launched only by the private-desktop acceptance driver"]
fn disposable_window_with_validated_preview() {
    CREW.with(|state| {
        let mut crew = state.borrow_mut();
        let chief = &mut crew.seats[1];
        assert!(chief.flow.begin(1));
        assert!(chief.flow.finish(1, crate::flow::DIGEST));
        chief.presented = chief.flow.preview_binding().cloned();
        crew.sequence = 1;
    });
    crate::main();
}
