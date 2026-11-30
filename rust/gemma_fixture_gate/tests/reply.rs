use gemma_fixture_gate::accepts_reply;
const GOOD: &str = r#"{"steps":[{"label":"first","action":"select","target":"fixture:button"},{"label":"second","action":"select","target":"fixture:button"}]}"#;
#[test]
fn exact_ordered_fixture() {
    assert!(accepts_reply(GOOD));
    assert!(accepts_reply(&format!(" {}\n", GOOD)));
}
#[test]
fn no_implicit_consent() {
    for bad in [
        GOOD.replace("\"steps\":", "\"consent\":true,\"steps\":"),
        GOOD.replace("\"first\"", "\"second\""),
        GOOD.replace("fixture:button", "outside"),
        GOOD.replace("\"action\":", "\"action\":\"refused\",\"action\":"),
        GOOD.replace("\"steps\":", "\"steps\":[],\"steps\":"),
        format!("{GOOD} trailing"),
        format!("{GOOD}{}", " ".repeat(2048)),
    ] {
        assert!(!accepts_reply(&bad));
    }
}
