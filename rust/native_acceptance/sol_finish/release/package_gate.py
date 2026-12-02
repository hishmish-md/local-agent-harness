"""Pin and reconcile the candidate, local release tag, and separate download."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
import subprocess

from ...offline_setup import verify as v
from ...setup_guest_evidence import collect
from ..installer import verify as installer
from ..repro import verify as repro
from ..repro.build import REV

TAG = re.compile(r"v[0-9][A-Za-z0-9._-]{0,63}")
ZIP = re.compile(r"[a-z0-9][a-z0-9._-]{0,118}\.zip")
IDENTITY = "tag tag_object source_revision asset candidate_sha256"
STAGE4 = (
    "stage4_plan_sha256 build_a_sha256 build_b_sha256 candidate_signer_report_sha256"
)


def pin(value: object) -> str:
    return v.token(value, v.SHA)


def approval(data: object) -> dict[str, object]:
    row = v.obj(
        data,
        f"schema_version mode {IDENTITY} {STAGE4} inventory_sha256 signer_sha256 journeys",
    )
    v.version(row["schema_version"])
    v.require(row["mode"] == "approved_release_plan", "release_mode")
    tag = v.token(row["tag"], TAG)
    asset = v.token(row["asset"], ZIP)
    v.require(".." not in tag and not tag.endswith((".", ".lock")), "tag_shape")
    v.require(".." not in asset, "asset_shape")
    for key in ("source_revision", "tag_object"):
        v.token(row[key], REV)
    for key in (
        *STAGE4.split(),
        "candidate_sha256",
        "inventory_sha256",
        "signer_sha256",
    ):
        pin(row[key])
    return row


def download_report(data: object, plan: dict[str, object]) -> str:
    row = v.obj(data, f"schema_version mode {IDENTITY} download_signer_report_sha256")
    v.version(row["schema_version"])
    v.require(row["mode"] == "post_download_observed", "download_mode")
    v.require(all(row[k] == plan[k] for k in IDENTITY.split()), "release_identity")
    return pin(row["download_signer_report_sha256"])


def check_tag(plan: dict[str, object], repo: Path) -> None:
    ref = f"refs/tags/{plan['tag']}"
    for spec, key in ((ref, "tag_object"), (ref + "^{commit}", "source_revision")):
        result = subprocess.run(
            ["git", "rev-parse", "--verify", "--end-of-options", spec],
            cwd=repo,
            capture_output=True,
            check=False,
            timeout=15,
        )
        if result.returncode != 0:
            raise FileNotFoundError
        v.require(
            result.stdout.strip() == str(plan[key]).encode("ascii"), "tag_binding"
        )


def check_download(path: Path, original: Path, plan: dict[str, object]) -> None:
    v.require(path.name == plan["asset"], "asset_name")
    v.require(not path.samefile(original), "download_not_separate")
    v.require(
        v.read_input(path, v.MAX_MEDIA)[0] == plan["candidate_sha256"], "download_bytes"
    )


def check_candidate_plan(data: object, plan: dict[str, object]) -> dict[str, object]:
    row = v.obj(data, repro.PLAN_FIELDS)
    pairs = (
        ("archive_sha256", "candidate_sha256"),
        *((k, k) for k in ("source_revision", "inventory_sha256", "signer_sha256")),
    )
    v.require(all(row[a] == plan[b] for a, b in pairs), "candidate_binding")
    return row


def check(
    root: Path, download: Path, plan: dict[str, object], witness_sha: str, repo: Path
) -> None:
    signer_sha = download_report(
        v.pinned_json(root / "download.json", witness_sha, "download_report_digest"),
        plan,
    )
    candidate = collect.local_directory(root / "candidate")
    stage4 = check_candidate_plan(
        v.pinned_json(
            candidate / "plan.json",
            pin(plan["stage4_plan_sha256"]),
            "stage4_plan_digest",
        ),
        plan,
    )
    check_tag(plan, repo)
    check_download(download, candidate / "artifact.zip", plan)
    external = root / "download-signer.json"
    v.require(
        not external.samefile(candidate / "signer-report.json"),
        "signer_report_not_separate",
    )
    sig = repro.signer(
        v.pinned_json(external, signer_sha, "download_signer_digest"), stage4
    )
    installer.file_digest(root / "download.sig", sig, "signature_bytes", v.MAX_JSON)
    status, result = repro.evaluate(
        argparse.Namespace(
            root=str(candidate),
            plan_sha256=plan["stage4_plan_sha256"],
            build_a_sha256=plan["build_a_sha256"],
            build_b_sha256=plan["build_b_sha256"],
            signer_report_sha256=plan["candidate_signer_report_sha256"],
        )
    )
    v.require(
        status == 0 and result["verdict"] == "package_evidence_consistent",
        "candidate_reproducibility",
    )
