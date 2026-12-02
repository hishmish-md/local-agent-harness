from __future__ import annotations
import re
import sys
from pathlib import Path
from typing import Any

PARITY_DIR = Path(__file__).resolve().parent.parent / "stage1_parity"
if str(PARITY_DIR) not in sys.path:
    sys.path.insert(0, str(PARITY_DIR))
import inventory  # noqa: E402

CELLS: tuple[str, ...] = (
    "compact@96dpi",
    "normal@96dpi",
    "compact@144dpi",
    "normal@144dpi",
)
ALLOWED_STATUSES = frozenset({"captured", "not_evaluated"})
ALLOWED_REASONS = frozenset({
    "ok",
    "canonical_reference_runtime_unavailable",
    "matched_dpi_unavailable",
    "accessibility_observation_unavailable",
})
REQUIRED_KEYS = frozenset({
    "surface_id", "kind", "label", "cell", "status", "reason",
    "initial_preview_dpi", "geometry_recorded", "a11y_recorded", "keyboard_recorded",
})
PRIVATE_PATH_RE = re.compile(r"([A-Za-z]:\\|/c/Users/|\\Users\\|/home/)")


def canonical_surfaces() -> list[tuple[int, str, str]]:
    out: list[tuple[int, str, str]] = []
    for sid, (_slug, label) in inventory.SCREENS.items():
        out.append((sid, "screen", label))
    for pid, (_slug, label) in inventory.PREVIEWS.items():
        out.append((pid, "preview", label))
    return out


def _is_strict_int(val: object) -> bool:
    return type(val) is int


def validate_row(row: dict[str, Any]) -> None:
    if set(row.keys()) != REQUIRED_KEYS:
        raise ValueError("invalid row keys")
    sid = row["surface_id"]
    kind = row["kind"]
    label = row["label"]
    cell = row["cell"]
    status = row["status"]
    reason = row["reason"]
    init_dpi = row["initial_preview_dpi"]
    if not _is_strict_int(sid) or kind not in ("screen", "preview"):
        raise ValueError("invalid surface identity")
    expected = inventory.SCREENS if kind == "screen" else inventory.PREVIEWS
    if sid not in expected or expected[sid][1] != label:
        raise ValueError("surface id/label mismatch")
    if cell not in CELLS or status not in ALLOWED_STATUSES or reason not in ALLOWED_REASONS:
        raise ValueError("invalid cell/status/reason")
    if status == "captured" and reason != "ok":
        raise ValueError("captured row must use reason=ok")
    if status == "not_evaluated" and reason == "ok":
        raise ValueError("not_evaluated row requires unavailable reason")
    if kind == "screen" and init_dpi is not None:
        raise ValueError("screen must not set initial_preview_dpi")
    if kind == "preview" and init_dpi is not None:
        if not _is_strict_int(init_dpi) or init_dpi <= 0:
            raise ValueError("invalid initial_preview_dpi")
    for flag in ("geometry_recorded", "a11y_recorded", "keyboard_recorded"):
        if type(row[flag]) is not bool:
            raise ValueError("flag must be bool")
    for val in row.values():
        if isinstance(val, str) and PRIVATE_PATH_RE.search(val):
            raise ValueError("private path leaked")


def validate_matrix(rows: list[dict[str, Any]]) -> None:
    seen: set[tuple[int, str]] = set()
    for row in rows:
        validate_row(row)
        key = (row["surface_id"], row["cell"])
        if key in seen:
            raise ValueError("duplicate surface/cell")
        seen.add(key)
    expected_count = len(canonical_surfaces()) * len(CELLS)
    if len(seen) != expected_count:
        raise ValueError(f"expected {expected_count} cells, got {len(seen)}")


def build_default_rows(reason_by_cell: dict[str, str]) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for sid, kind, label in canonical_surfaces():
        for cell in CELLS:
            reason = reason_by_cell[cell]
            status = "captured" if reason == "ok" else "not_evaluated"
            rows.append({
                "surface_id": sid, "kind": kind, "label": label, "cell": cell,
                "status": status, "reason": reason,
                "initial_preview_dpi": None,
                "geometry_recorded": status == "captured",
                "a11y_recorded": status == "captured",
                "keyboard_recorded": status == "captured",
            })
    validate_matrix(rows)
    return rows


def render_markdown_table(rows: list[dict[str, Any]]) -> str:
    validate_matrix(rows)
    lines = [
        "# Stage 1 Canonical Build 23 Reference Coverage Table (Sanitized)",
        "",
        "- Packet: F-NEON-01 / existing finish packet 7345218349 (status correction 7352751748)",
        "- Surfaces: 9 screens (100-108) + 6 previews (5300-5305) = 15 surfaces x 4 cells = 60 cells",
        "- Public-safe notice: No private captures, local paths, binaries, or raw accessibility dumps.",
        "",
        "| ID | Kind | Surface | compact@96dpi | normal@96dpi | compact@144dpi | normal@144dpi |",
        "|---|---|---|---|---|---|---|",
    ]
    by_id: dict[int, dict[str, dict[str, Any]]] = {}
    for r in rows:
        by_id.setdefault(r["surface_id"], {})[r["cell"]] = r
    for sid, kind, label in canonical_surfaces():
        cells = [f"{by_id[sid][c]['status']} ({by_id[sid][c]['reason']})" for c in CELLS]
        lines.append(f"| {sid} | {kind} | {label} | {cells[0]} | {cells[1]} | {cells[2]} | {cells[3]} |")
    return "\n".join(lines) + "\n"


def run_self_test() -> None:
    base = build_default_rows({
        "compact@96dpi": "matched_dpi_unavailable",
        "normal@96dpi": "matched_dpi_unavailable",
        "compact@144dpi": "canonical_reference_runtime_unavailable",
        "normal@144dpi": "canonical_reference_runtime_unavailable",
    })
    assert len(base) == 60
    md = render_markdown_table(base)
    assert not PRIVATE_PATH_RE.search(md)
    bad_cases: list[dict[str, Any]] = [
        {**base[0], "label": "Crew Runs"},
        {**base[0], "status": "not_evaluated", "reason": "ok"},
        {**base[0], "status": "captured", "reason": "matched_dpi_unavailable"},
        {**base[36], "initial_preview_dpi": True},
        {**base[0], "reason": "C:\\Users\\leak"},
    ]
    for idx, bad in enumerate(bad_cases):
        try:
            validate_row(bad)
        except ValueError:
            continue
        raise AssertionError(f"negative control {idx} was not rejected")
    print("PASS: capture_schema self-test (60 cells, 5/5 negative controls rejected)")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        run_self_test()
    else:
        sys.stderr.write("usage: capture_schema.py --self-test\n")
        sys.exit(2)
