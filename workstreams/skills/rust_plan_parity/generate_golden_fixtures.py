"""Generate versioned golden fixtures from the actual Python reference modules."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import sys
from typing import Any

_DIR = Path(__file__).resolve().parent
_SKILLS_DIR = _DIR.parent
for _sub in ("plan_dryrun_checks", "plan_preview_card", "plan_controller_contract"):
    _p = str(_SKILLS_DIR / _sub)
    if _p not in sys.path:
        sys.path.append(_p)

from consent_check import make_synthetic_consent  # noqa: E402
from contract import build_controller_input  # noqa: E402
from preview_card import build_preview_card, render_card_text  # noqa: E402
from validator import build_demo_envelope  # noqa: E402

GOLDEN_SCHEMA = "rust_plan_parity_golden_v1"
BASE_SHA = "014b5f54c2e01d2c1f04d2c2af61e3a4a2edddab"
OUTPUT_PATH = _DIR / "fixtures" / "golden_fixtures_v1.json"


def build_cases() -> list[dict[str, Any]]:
    valid_env, _ = build_demo_envelope("valid")
    reord_env, _ = build_demo_envelope("reordered")
    refused_env, _ = build_demo_envelope("refused_unknown_target")
    valid_consent = make_synthetic_consent(valid_env, revision=1)

    alias_sub_env = copy.deepcopy(valid_env)
    alias_sub_env["steps"][2]["step_id"] = "step-preview-alt"

    empty_env = copy.deepcopy(valid_env)
    empty_env["steps"] = []
    empty_consent = make_synthetic_consent(empty_env, revision=1)

    dup_step_env = copy.deepcopy(valid_env)
    dup_step_env["steps"][1]["step_id"] = dup_step_env["steps"][0]["step_id"]

    missing_sim_env = copy.deepcopy(valid_env)
    missing_sim_env.pop("simulated")

    missing_consent = dict(valid_consent)
    missing_consent.pop("approved_fingerprint")

    extra_env = copy.deepcopy(valid_env)
    extra_env["unexpected_secret"] = "SECRET_ENV_EXTRA_991"

    extra_consent = dict(valid_consent)
    extra_consent["extra_token"] = "SECRET_CONSENT_EXTRA_992"

    live_consent = dict(valid_consent)
    live_consent["live_actions_allowed"] = True

    probe_env = {
        "schema": "SECRET_PROBE_SCHEMA_993",
        "alias": "/etc/secret-host-path",
        "steps": ["SECRET_STEP_994"],
    }
    probe_consent = {
        "consent_schema": "SECRET_CONSENT_995",
        "live_actions_allowed": False,
    }

    raw_specs: tuple[tuple[str, str, Any, Any, int, list[str]], ...] = (
        ("unchanged_matching_consent", "reference_parity", valid_env, valid_consent, 1, []),
        ("reordered_steps", "reference_parity", reord_env, valid_consent, 1, []),
        ("same_count_alias_replacement", "reference_parity", alias_sub_env, valid_consent, 1, ["step-preview-alt"]),
        ("stale_consent", "reference_parity", valid_env, valid_consent, 2, []),
        ("empty_plan_valid_consent", "reference_parity", empty_env, valid_consent, 1, []),
        ("empty_plan_matching_consent", "reference_parity", empty_env, empty_consent, 1, []),
        ("refused_preview", "reference_parity", refused_env, valid_consent, 1, ["/etc/secret-host-path"]),
        ("duplicate_step_id", "reference_parity", dup_step_env, valid_consent, 1, []),
        ("missing_simulated_field", "reference_parity", missing_sim_env, valid_consent, 1, []),
        ("missing_consent_field", "reference_parity", valid_env, missing_consent, 1, []),
        ("extra_envelope_field", "reference_parity", extra_env, valid_consent, 1, ["SECRET_ENV_EXTRA_991"]),
        ("extra_consent_field", "reference_parity", valid_env, extra_consent, 1, ["SECRET_CONSENT_EXTRA_992"]),
        ("live_action_forbidden", "reference_parity", valid_env, live_consent, 1, []),
        ("malformed_non_dict_envelope", "reference_parity", "SECRET_BAD_ENV_996", valid_consent, 1, ["SECRET_BAD_ENV_996"]),
        ("malformed_non_dict_consent", "reference_parity", valid_env, "SECRET_BAD_CONSENT_997", 1, ["SECRET_BAD_CONSENT_997"]),
        ("raw_secret_path_no_echo_probe", "reference_parity", probe_env, probe_consent, 1, ["SECRET_PROBE_SCHEMA_993", "/etc/secret-host-path", "SECRET_STEP_994", "SECRET_CONSENT_995"]),
    )

    out: list[dict[str, Any]] = []
    for case_id, category, env_doc, consent_doc, rev, forbidden in raw_specs:
        p_doc, p_code = build_preview_card(env_doc, consent_doc, current_revision=rev)
        p_text = render_card_text(p_doc)
        k_doc, k_code = build_controller_input(env_doc, consent_doc, current_revision=rev)
        out.append(
            {
                "case_id": case_id,
                "category": category,
                "input": {
                    "envelope": env_doc,
                    "consent": consent_doc,
                    "current_revision": rev,
                },
                "forbidden_echo_markers": forbidden,
                "expected": {
                    "preview_exit": p_code,
                    "preview_card": p_doc,
                    "preview_text": p_text,
                    "contract_exit": k_code,
                    "controller_input": k_doc,
                },
            }
        )
    return out


def main() -> int:
    payload: dict[str, Any] = {
        "schema": GOLDEN_SCHEMA,
        "schema_version": 1,
        "base_sha": BASE_SHA,
        "cases": build_cases(),
    }
    OUTPUT_PATH.parent.mkdir(parents=True, exist_ok=True)
    rendered = json.dumps(payload, indent=2, sort_keys=False) + "\n"
    OUTPUT_PATH.write_text(rendered, encoding="utf-8", newline="\n")
    print(f"WROTE {len(payload['cases'])} golden cases to {OUTPUT_PATH.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
