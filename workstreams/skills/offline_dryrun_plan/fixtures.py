"""Built-in inert synthetic fixture skill specs for offline_dryrun_plan."""

from __future__ import annotations

from typing import Any


def make_valid_fixture() -> dict[str, Any]:
    """Return a valid out-of-order synthetic skill spec for deterministic planning."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": 1,
        "steps": [
            {
                "step_id": "step-preview",
                "kind": "preview_output",
                "target": "fixture://skill/preview",
                "order": 3,
            },
            {
                "step_id": "step-inspect",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 1,
            },
            {
                "step_id": "step-validate",
                "kind": "validate_schema",
                "target": "fixture://skill/schema",
                "order": 2,
            },
        ],
    }


def make_unknown_target_fixture() -> dict[str, Any]:
    """Return a synthetic spec attempting a host-like unknown target."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": 1,
        "steps": [
            {
                "step_id": "step-bad-target",
                "kind": "inspect_manifest",
                "target": "/etc/secret-host-path",
                "order": 1,
            }
        ],
    }


def make_invalid_type_fixture() -> dict[str, Any]:
    """Return a synthetic spec with a boolean passed where an int is required."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": True,
        "steps": [
            {
                "step_id": "step-inspect",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 1,
            }
        ],
    }


def make_duplicate_step_fixture() -> dict[str, Any]:
    """Return a synthetic spec containing duplicate step IDs."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": 1,
        "steps": [
            {
                "step_id": "step-dup",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 1,
            },
            {
                "step_id": "step-dup",
                "kind": "validate_schema",
                "target": "fixture://skill/schema",
                "order": 2,
            },
        ],
    }


def make_extra_field_fixture() -> dict[str, Any]:
    """Return a synthetic spec containing an unexpected extra field."""
    return {
        "skill_id": "fixture-skill-alpha",
        "version": 1,
        "unexpected_secret": "do-not-echo-token",
        "steps": [
            {
                "step_id": "step-inspect",
                "kind": "inspect_manifest",
                "target": "fixture://skill/manifest",
                "order": 1,
            }
        ],
    }
