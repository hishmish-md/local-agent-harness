//! Local Gemma reply boundary: preview eligibility only, never consent.
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    steps: [Step; 2],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    label: String,
    action: String,
    target: String,
}

pub fn accepts_reply(reply: &str) -> bool {
    if reply.chars().take(2049).count() > 2048 {
        return false;
    }
    // Deserialize structs directly: parsing into a Value first loses duplicate keys.
    if !reply
        .trim_start_matches([' ', '\t', '\r', '\n'])
        .starts_with('{')
    {
        return false;
    }
    let Ok(raw) = serde_json::from_str::<serde_json::Value>(reply) else {
        return false;
    };
    if !raw
        .get("steps")
        .and_then(|x| x.as_array())
        .is_some_and(|rows| rows.iter().all(|r| r.is_object()))
    {
        return false;
    }
    let Ok(plan) = serde_json::from_str::<Suggestion>(reply) else {
        return false;
    };
    plan.steps
        .iter()
        .zip(["first", "second"])
        .all(|(row, label)| {
            row.label == label && row.action == "select" && row.target == "fixture:button"
        })
}
