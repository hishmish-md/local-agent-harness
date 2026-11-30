//! Integration and golden-fixture parity tests for rust_plan_parity.

use rust_plan_parity::json::{parse_json, JsonError, JsonValue};
use rust_plan_parity::json_fmt::to_pretty_json;
use rust_plan_parity::sha256::{constant_time_eq, sha256_hex};
use rust_plan_parity::{
    evaluate_controller_input, evaluate_preview_card, refuse_preview_card, reject_controller_input,
    render_preview_text,
};

const GOLDEN_JSON: &str = include_str!("../fixtures/golden_fixtures_v1.json");

#[test]
fn test_sha256_known_vectors_and_constant_time_eq() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(constant_time_eq("abcdef", "abcdef"));
    assert!(!constant_time_eq("abcdef", "abcdeg"));
    assert!(!constant_time_eq("abc", "abcd"));
}

#[test]
fn test_strict_json_rejects_duplicate_keys_and_trailing_garbage() {
    assert_eq!(
        parse_json(r#"{"a": 1, "a": 2}"#),
        Err(JsonError::DuplicateKey)
    );
    assert_eq!(parse_json(r#"{"a": 1} trailing"#), Err(JsonError::Syntax));
    assert_eq!(
        parse_json(r#"{"a": true}"#)
            .ok()
            .and_then(|v| v.get("a").and_then(JsonValue::as_i64)),
        None
    );
}

#[test]
fn test_all_golden_fixtures_exact_parity_and_no_echo() {
    let root = parse_json(GOLDEN_JSON).expect("golden fixture JSON must parse");
    let cases = root
        .get("cases")
        .and_then(JsonValue::as_array)
        .expect("cases array");
    assert_eq!(cases.len(), 16);

    for case in cases {
        let case_id = case
            .get("case_id")
            .and_then(JsonValue::as_str)
            .expect("case_id");
        let inp = case.get("input").expect("input");
        let exp = case.get("expected").expect("expected");
        let env_val = inp.get("envelope").expect("envelope");
        let con_val = inp.get("consent").expect("consent");
        let rev_val = inp.get("current_revision").expect("current_revision");

        let (p_doc, p_code) = evaluate_preview_card(env_val, con_val, rev_val);
        let p_text = render_preview_text(&p_doc);
        let (k_doc, k_code) = evaluate_controller_input(env_val, con_val, rev_val);

        let exp_p_code = exp
            .get("preview_exit")
            .and_then(JsonValue::as_i64)
            .expect("preview_exit") as i32;
        let exp_k_code = exp
            .get("contract_exit")
            .and_then(JsonValue::as_i64)
            .expect("contract_exit") as i32;
        let exp_p_doc = exp.get("preview_card").expect("preview_card");
        let exp_p_text = exp
            .get("preview_text")
            .and_then(JsonValue::as_str)
            .expect("preview_text");
        let exp_k_doc = exp.get("controller_input").expect("controller_input");

        assert_eq!(p_code, exp_p_code, "preview exit mismatch for {case_id}");
        assert_eq!(k_code, exp_k_code, "contract exit mismatch for {case_id}");
        assert_eq!(
            to_pretty_json(&p_doc),
            to_pretty_json(exp_p_doc),
            "preview json mismatch for {case_id}"
        );
        assert_eq!(p_text, exp_p_text, "preview text mismatch for {case_id}");
        assert_eq!(
            to_pretty_json(&k_doc),
            to_pretty_json(exp_k_doc),
            "contract json mismatch for {case_id}"
        );

        assert_eq!(
            k_doc.get("simulated").and_then(JsonValue::as_bool),
            Some(true)
        );
        assert_eq!(
            k_doc.get("executed").and_then(JsonValue::as_bool),
            Some(false)
        );
        assert_eq!(
            k_doc
                .get("execution_triggered")
                .and_then(JsonValue::as_bool),
            Some(false)
        );
        assert_eq!(
            k_doc
                .get("live_action_authorized")
                .and_then(JsonValue::as_bool),
            Some(false)
        );

        if exp_k_code != 0 {
            assert_eq!(
                k_doc
                    .get("controller_eligible")
                    .and_then(JsonValue::as_bool),
                Some(false)
            );
            assert_eq!(
                k_doc
                    .get("steps")
                    .and_then(JsonValue::as_array)
                    .map(<[JsonValue]>::len),
                Some(0)
            );
        }

        let combined = format!(
            "{}\n{}\n{}",
            to_pretty_json(&p_doc),
            p_text,
            to_pretty_json(&k_doc)
        );
        if let Some(markers) = case
            .get("forbidden_echo_markers")
            .and_then(JsonValue::as_array)
        {
            for marker in markers {
                if let Some(s) = marker.as_str() {
                    assert!(
                        !combined.contains(s),
                        "leaked forbidden marker {s} in {case_id}"
                    );
                }
            }
        }
    }
}

#[test]
fn test_refusal_sanitization_drops_unknown_alias_and_reason() {
    let (p_doc, p_code) = refuse_preview_card("SECRET_REASON", Some("SECRET_ALIAS"));
    let (k_doc, k_code) = reject_controller_input("SECRET_REASON", Some("SECRET_ALIAS"));
    assert_eq!((p_code, k_code), (2, 2));
    assert_eq!(
        p_doc.get("reason").and_then(JsonValue::as_str),
        Some("invalid_argument")
    );
    assert_eq!(
        k_doc.get("reason").and_then(JsonValue::as_str),
        Some("invalid_argument")
    );
    assert_eq!(p_doc.get("alias"), Some(&JsonValue::Null));
    assert_eq!(k_doc.get("alias"), Some(&JsonValue::Null));
    assert!(!to_pretty_json(&p_doc).contains("SECRET_"));
    assert!(!to_pretty_json(&k_doc).contains("SECRET_"));
}
