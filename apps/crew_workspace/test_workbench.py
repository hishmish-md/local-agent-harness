"""Offline unittest suite for the Agent Harness crew_workspace workbench.

Verifies:
1. Strict offline boundaries, CSP directives, and classic script loading order.
2. Preservation of Astra's workspace.js / tint.js DOM contract and motion guarantees.
3. Workbench product surface contract (typography, backdrop, views, fixtures, validators).
4. Portable bundle allowlist and staging integration via tools.employee_preview_bundle.
"""

from __future__ import annotations

from html.parser import HTMLParser
import json
from pathlib import Path
import re
import sys
import tempfile
import unittest

CREW_WORKSPACE_DIR = Path(__file__).resolve().parent
REPO_ROOT = CREW_WORKSPACE_DIR.parents[1]

if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools.employee_preview_bundle import (  # noqa: E402
    ALLOWLIST_RUNTIME_FILES,
    INVENTORY_FILENAME,
    build_bundle,
)

INDEX_HTML = CREW_WORKSPACE_DIR / "index.html"
WORKBENCH_CSS = CREW_WORKSPACE_DIR / "workbench.css"
WORKBENCH_DATA_JS = CREW_WORKSPACE_DIR / "workbench_data.js"
WORKBENCH_JS = CREW_WORKSPACE_DIR / "workbench.js"
WORKSPACE_JS = CREW_WORKSPACE_DIR / "workspace.js"

WORKBENCH_RUNTIME_ASSETS = (
    "apps/crew_workspace/bots.css",
    "apps/crew_workspace/bots.js",
    "apps/crew_workspace/index.html",
    "apps/crew_workspace/model.js",
    "apps/crew_workspace/shell.css",
    "apps/crew_workspace/tint.js",
    "apps/crew_workspace/workbench.css",
    "apps/crew_workspace/workbench.js",
    "apps/crew_workspace/workbench_data.js",
    "apps/crew_workspace/workspace.js",
)


class _IndexHTMLInspector(HTMLParser):
    """Lightweight HTML parser to collect tags, IDs, scripts, selects, and nesting."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.ids: set[str] = set()
        self.elements_by_id: dict[str, tuple[str, dict[str, str | None]]] = {}
        self.csp_contents: list[str] = []
        self.scripts: list[dict[str, str | None]] = []
        self.nav_views: list[str] = []
        self.nav_in_progress_views: set[str] = set()
        self.panel_views: list[str] = []
        self.chat_agent_options: list[str] = []
        self.inline_event_attrs: list[tuple[str, str]] = []
        self.rail_footer_contains_settings_btn = False
        self.history_has_h3_recent_runs = False
        self.history_has_ul = False

        self._tag_stack: list[tuple[str, dict[str, str | None]]] = []
        self._in_chat_agent = False
        self._in_option = False
        self._current_option_text: list[str] = []
        self._in_nav_btn_view: str | None = None
        self._in_nav_tag = False
        self._current_nav_tag_text: list[str] = []
        self._in_history_h3 = False
        self._history_h3_text: list[str] = []

    def _inside_id(self, target_id: str) -> bool:
        for _tag, attrs in self._tag_stack:
            if attrs.get("id") == target_id:
                return True
        return False

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attr_map = dict(attrs)
        tag_lower = tag.lower()

        for attr_name in attr_map:
            if attr_name.lower().startswith("on"):
                self.inline_event_attrs.append((tag_lower, attr_name))

        el_id = attr_map.get("id")
        if el_id:
            self.ids.add(el_id)
            self.elements_by_id[el_id] = (tag_lower, attr_map)

        if tag_lower == "meta":
            http_equiv = (attr_map.get("http-equiv") or "").strip().lower()
            if http_equiv == "content-security-policy":
                content = attr_map.get("content") or ""
                self.csp_contents.append(content)

        if tag_lower == "script":
            self.scripts.append(attr_map)

        if tag_lower == "button" and "data-view" in attr_map:
            view_name = attr_map.get("data-view") or ""
            self.nav_views.append(view_name)
            self._in_nav_btn_view = view_name

        if tag_lower == "span" and self._in_nav_btn_view is not None:
            cls = attr_map.get("class") or ""
            if "wb-nav-tag" in cls.split():
                self._in_nav_tag = True
                self._current_nav_tag_text = []

        if tag_lower == "section" and "data-view-panel" in attr_map:
            self.panel_views.append(attr_map.get("data-view-panel") or "")

        if el_id == "rail-settings-btn" and self._inside_id("rail-footer"):
            self.rail_footer_contains_settings_btn = True

        if self._inside_id("history"):
            if tag_lower == "h3":
                self._in_history_h3 = True
                self._history_h3_text = []
            elif tag_lower == "ul":
                self.history_has_ul = True

        if tag_lower == "select" and el_id == "wb-chat-agent":
            self._in_chat_agent = True
        elif tag_lower == "option" and self._in_chat_agent:
            self._in_option = True
            self._current_option_text = []

        self._tag_stack.append((tag_lower, attr_map))

    def handle_endtag(self, tag: str) -> None:
        tag_lower = tag.lower()

        if tag_lower == "span" and self._in_nav_tag:
            text = "".join(self._current_nav_tag_text).strip().lower()
            if "in progress" in text and self._in_nav_btn_view is not None:
                self.nav_in_progress_views.add(self._in_nav_btn_view)
            self._in_nav_tag = False
            self._current_nav_tag_text = []

        if tag_lower == "button" and self._in_nav_btn_view is not None:
            self._in_nav_btn_view = None

        if tag_lower == "h3" and self._in_history_h3:
            if "".join(self._history_h3_text).strip() == "Recent runs":
                self.history_has_h3_recent_runs = True
            self._in_history_h3 = False
            self._history_h3_text = []

        if tag_lower == "option" and self._in_option:
            self.chat_agent_options.append("".join(self._current_option_text).strip())
            self._in_option = False
            self._current_option_text = []
        elif tag_lower == "select" and self._in_chat_agent:
            self._in_chat_agent = False

        for idx in range(len(self._tag_stack) - 1, -1, -1):
            if self._tag_stack[idx][0] == tag_lower:
                del self._tag_stack[idx:]
                break

    def handle_data(self, data: str) -> None:
        if self._in_option:
            self._current_option_text.append(data)
        if self._in_nav_tag:
            self._current_nav_tag_text.append(data)
        if self._in_history_h3:
            self._history_h3_text.append(data)


def _read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def _parse_index_html() -> _IndexHTMLInspector:
    parser = _IndexHTMLInspector()
    parser.feed(_read_text(INDEX_HTML))
    parser.close()
    return parser


class TestOfflineBoundariesAndCSP(unittest.TestCase):
    """Verify strict offline CSP, zero network/eval primitives, and classic script order."""

    def test_strict_csp_meta_present(self) -> None:
        inspector = _parse_index_html()
        self.assertEqual(len(inspector.csp_contents), 1, "Expected exactly one CSP meta tag in index.html.")
        csp = inspector.csp_contents[0]
        required_directives = (
            "default-src 'none'",
            "script-src 'self'",
            "connect-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
        )
        for directive in required_directives:
            self.assertIn(directive, csp)

    def test_zero_network_or_eval_primitives_across_workbench_files(self) -> None:
        self.assertTrue(WORKBENCH_JS.is_file(), "Expected apps/crew_workspace/workbench.js to exist.")

        forbidden_tokens = (
            "http://",
            "https://",
            "ws://",
            "wss://",
            "@import",
            "XMLHttpRequest",
            "WebSocket",
            "sendBeacon",
            "eval(",
            "new Function",
        )
        inline_handler_re = re.compile(r"\bon(?:click|input|change)\s*=", re.IGNORECASE)

        files_to_check = (INDEX_HTML, WORKBENCH_CSS, WORKBENCH_DATA_JS, WORKBENCH_JS)
        for path in files_to_check:
            content = _read_text(path)
            for token in forbidden_tokens:
                self.assertNotIn(
                    token,
                    content,
                    f"Forbidden network/eval token {token!r} found in {path.name}.",
                )
            self.assertIsNone(
                inline_handler_re.search(content),
                f"Inline HTML event handler found in {path.name}.",
            )

            # workbench_data.js defines a static FORBIDDEN_SKILL_MARKERS denylist string "'fetch('"
            # for declarative skill validation; ensure no actual fetch( call appears anywhere.
            if path == WORKBENCH_DATA_JS:
                stripped = content.replace("'fetch('", "")
                self.assertNotIn("fetch(", stripped, "Unexpected fetch( found in workbench_data.js.")
            else:
                self.assertNotIn("fetch(", content, f"Forbidden fetch( found in {path.name}.")

        inspector = _parse_index_html()
        self.assertEqual(
            inspector.inline_event_attrs,
            [],
            f"Inline event attributes found in index.html: {inspector.inline_event_attrs}",
        )

    def test_classic_script_load_order_and_no_es_modules(self) -> None:
        inspector = _parse_index_html()
        expected_order = [
            "bots.js",
            "model.js",
            "tint.js",
            "workspace.js",
            "planner.js",
            "workbench_data.js",
            "workbench.js",
            "roadmap.js",
        ]
        actual_srcs = [s.get("src") for s in inspector.scripts]
        self.assertEqual(actual_srcs, expected_order)

        for script_attrs in inspector.scripts:
            script_type = (script_attrs.get("type") or "").strip().lower()
            self.assertNotEqual(script_type, "module", "ES module scripts are not allowed in offline bundle.")

        es_module_re = re.compile(r"^\s*(?:import|export)\b", re.MULTILINE)
        for js_path in (WORKBENCH_DATA_JS, WORKBENCH_JS):
            self.assertTrue(js_path.is_file(), f"Missing {js_path.name}.")
            js_text = _read_text(js_path)
            self.assertIsNone(
                es_module_re.search(js_text),
                f"ES module import/export syntax found in {js_path.name}.",
            )


class TestAstraWorkspacePreservation(unittest.TestCase):
    """Verify Astra's workspace.js / tint.js DOM IDs, history list, and static rail guarantees."""

    def test_required_astra_dom_ids_present(self) -> None:
        inspector = _parse_index_html()
        required_ids = (
            "rail",
            "collapse",
            "bots",
            "history",
            "crumb",
            "theme",
            "swatches",
            "custom",
            "runid",
            "title",
            "status",
            "prompt",
            "activity",
            "companion",
            "name",
            "mode",
            "primary",
            "known",
            "unknown",
            "log",
        )
        for dom_id in required_ids:
            self.assertIn(dom_id, inspector.ids, f"Missing required Astra DOM ID #{dom_id}.")

    def test_history_section_intact_in_index_html(self) -> None:
        inspector = _parse_index_html()
        self.assertTrue(inspector.history_has_h3_recent_runs, "Expected <h3>Recent runs</h3> inside #history.")
        self.assertTrue(inspector.history_has_ul, "Expected <ul> inside #history.")

        html_text = _read_text(INDEX_HTML)
        self.assertRegex(
            html_text,
            r'<section\s+id="history">\s*<h3>Recent runs</h3>\s*<ul></ul>\s*</section>',
        )

    def test_workspace_js_log_rename_and_paint_step_untouched(self) -> None:
        ws_text = _read_text(WORKSPACE_JS)
        self.assertIn("textContent='Log'", ws_text)
        self.assertIn("function paintStep(", ws_text)
        self.assertIn("fill.animate(", ws_text)

    def test_workbench_css_preserves_static_rail_and_reduced_motion(self) -> None:
        css_text = _read_text(WORKBENCH_CSS)
        self.assertIn("@media (prefers-reduced-motion: reduce)", css_text)

        # Strip comments before inspecting CSS rules for animation targeting nav#bots or static avatars.
        css_no_comments = re.sub(r"/\*.*?\*/", "", css_text, flags=re.DOTALL)
        reduced_motion_idx = css_no_comments.find("@media (prefers-reduced-motion: reduce)")
        normal_css = css_no_comments[:reduced_motion_idx] if reduced_motion_idx != -1 else css_no_comments

        for match in re.finditer(r"([^{}]+)\{([^{}]+)\}", normal_css):
            selector = match.group(1)
            body = match.group(2)
            if "nav#bots" in selector or "#bots" in selector or ".avatar" in selector:
                self.assertNotRegex(
                    body,
                    re.compile(r"\banimation\s*:", re.IGNORECASE),
                    f"Static rail selector {selector.strip()!r} must not declare animation rules.",
                )


class TestWorkbenchProductSurfaceContract(unittest.TestCase):
    """Verify typography, backdrop, brand, roster sizing, views, chat, and offline fixtures."""

    def test_typography_and_backdrop_in_workbench_css(self) -> None:
        css_text = _read_text(WORKBENCH_CSS)
        self.assertIn("--font-greeting: Georgia", css_text)
        self.assertIn(".wb-greeting", css_text)
        self.assertIn("font-family: var(--font-greeting)", css_text)
        self.assertIn('--font-sans: "Segoe UI Variable"', css_text)
        self.assertIn('--font-mono: "Cascadia Mono"', css_text)

        self.assertIn("--tint-hue:", css_text)
        self.assertIn("color-mix(", css_text)
        self.assertIn("radial-gradient(", css_text)

        for semantic_var in ("--status-done:", "--status-pending:", "--status-error:"):
            self.assertNotIn(
                semantic_var,
                css_text,
                f"workbench.css must not override semantic token {semantic_var}",
            )

    def test_brand_roster_icons_and_collapsed_settings_gear(self) -> None:
        inspector = _parse_index_html()
        html_text = _read_text(INDEX_HTML)
        css_text = _read_text(WORKBENCH_CSS)

        self.assertIn("wb-brand", html_text)
        self.assertIn("Agent Harness", html_text)
        self.assertIn(".wb-brand", css_text)

        avatar_block = re.search(
            r"nav#bots\s+\.avatar\s*\{([^}]+)\}",
            css_text,
        )
        self.assertIsNotNone(avatar_block, "Expected nav#bots .avatar rule in workbench.css.")
        block_text = avatar_block.group(1) if avatar_block else ""
        width_match = re.search(r"width\s*:\s*(\d+)px", block_text)
        height_match = re.search(r"height\s*:\s*(\d+)px", block_text)
        self.assertIsNotNone(width_match)
        self.assertIsNotNone(height_match)
        self.assertGreaterEqual(int(width_match.group(1)), 72)
        self.assertGreaterEqual(int(height_match.group(1)), 72)

        self.assertIn("rail-footer", inspector.ids)
        self.assertIn("rail-settings-btn", inspector.ids)
        self.assertTrue(
            inspector.rail_footer_contains_settings_btn,
            "#rail-settings-btn must be inside #rail-footer.",
        )

    def test_tint_hue_sliders(self) -> None:
        inspector = _parse_index_html()
        for slider_id in ("tint-hue", "set-tint-hue"):
            self.assertIn(slider_id, inspector.elements_by_id)
            tag, attrs = inspector.elements_by_id[slider_id]
            self.assertEqual(tag, "input")
            self.assertEqual(attrs.get("type"), "range")
            self.assertEqual(attrs.get("min"), "0")
            self.assertEqual(attrs.get("max"), "360")

    def test_default_display_name_and_time_greetings(self) -> None:
        html_text = _read_text(INDEX_HTML)
        data_js = _read_text(WORKBENCH_DATA_JS)

        self.assertIn("hish", html_text)
        self.assertIn("DEFAULT_DISPLAY_NAME = 'hish'", data_js)
        for bucket in ("morning:", "afternoon:", "evening:", "night:"):
            self.assertIn(bucket, data_js)
        self.assertIn("function getTimeBucket(", data_js)
        self.assertIn("function pickGreeting(", data_js)

    def test_offline_chat_agents_and_truthful_messaging(self) -> None:
        inspector = _parse_index_html()
        self.assertIn("wb-chat-agent", inspector.ids)
        self.assertEqual(
            inspector.chat_agent_options,
            ["Coder", "Chief", "Researcher", "Auditor"],
        )

        data_js = _read_text(WORKBENCH_DATA_JS)
        self.assertIn("function buildOfflineChatReply(", data_js)
        self.assertIn("Offline deterministic response", data_js)
        self.assertIn("unverified/unavailable", data_js)
        self.assertNotIn("Gemma E2B inference is verified", data_js)
        self.assertNotIn("Gemma E2B inference is connected", data_js)

    def test_all_nine_views_and_disabled_live_execution_buttons(self) -> None:
        inspector = _parse_index_html()
        expected_views = [
            "home",
            "workspace",
            "readiness",
            "skills",
            "skill-creator",
            "models",
            "isolation",
            "portable",
            "settings",
        ]
        self.assertEqual(inspector.nav_views, expected_views)
        self.assertEqual(inspector.panel_views, expected_views)

        for partial_view in ("skills", "skill-creator", "models"):
            self.assertIn(
                partial_view,
                inspector.nav_in_progress_views,
                f"Expected 'in progress' tag on {partial_view} nav button.",
            )

        for btn_id in ("wb-readiness-start-disabled", "wb-skill-record-disabled", "sk-approve-btn"):
            self.assertIn(btn_id, inspector.elements_by_id)
            tag, attrs = inspector.elements_by_id[btn_id]
            self.assertEqual(tag, "button")
            self.assertIn("disabled", attrs, f"Expected disabled attribute on #{btn_id}.")

    def test_workbench_data_fixtures_scenarios_and_validators(self) -> None:
        data_js = _read_text(WORKBENCH_DATA_JS)

        readiness_fixed_texts = (
            "Simulator available (offline inert fixture)",
            "Real local inference not verified",
            "Consent required (not granted)",
            "Stop availability unknown until a run exists",
        )
        for text in readiness_fixed_texts:
            self.assertIn(text, data_js)

        normal_scenarios = (
            "normal-mode-blocked",
            "normal-completion",
            "revoke-during-wait",
            "withheld-stop-ack",
            "window-close-cancels",
        )
        for scenario_id in normal_scenarios:
            self.assertIn(f"id: '{scenario_id}'", data_js)

        browser_scenarios = (
            "browser-missing-backend",
            "browser-consent-denied",
            "browser-stop-before-dispatch",
            "browser-stop-after-dispatch",
            "browser-pause-stop-before-dispatch",
            "browser-pause-revoke-before-dispatch",
            "browser-dispatch-then-stop",
            "browser-verified-flow",
            "browser-window-close",
            "browser-live-probe",
            "browser-disconnect-before-dispatch",
            "browser-write-sent-result-unknown",
            "browser-dispatch-unconfirmed",
            "browser-readback-ok-cleanup-failed",
            "browser-worker-vanishes-after-claim",
            "browser-success-code-missing-readback",
        )
        self.assertEqual(len(browser_scenarios), 16)
        for scenario_id in browser_scenarios:
            self.assertIn(f"id: '{scenario_id}'", data_js)

        for fn_name in (
            "validateDeclarativeSkill",
            "validateManifestPolicy",
            "buildOfflineChatReply",
        ):
            self.assertIn(f"function {fn_name}(", data_js)
            self.assertIn(f"{fn_name}: {fn_name}", data_js)


class TestPortableBundleIntegration(unittest.TestCase):
    """Verify crew_workspace runtime assets are allowlisted and staged cleanly without tests."""

    def test_allowlist_contains_all_crew_workspace_runtime_assets_and_no_tests(self) -> None:
        for rel_path in WORKBENCH_RUNTIME_ASSETS:
            self.assertIn(rel_path, ALLOWLIST_RUNTIME_FILES)

        for entry in ALLOWLIST_RUNTIME_FILES:
            filename = Path(entry).name
            self.assertFalse(
                filename.startswith("test_") and filename.endswith(".py"),
                f"Test file {entry!r} must never appear in ALLOWLIST_RUNTIME_FILES.",
            )
        self.assertNotIn("apps/crew_workspace/test_workbench.py", ALLOWLIST_RUNTIME_FILES)

    def test_build_bundle_stages_runtime_assets_and_excludes_test_workbench(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_dir:
            bundle_dir = Path(tmp_dir) / "portable_bundle"
            result = build_bundle(bundle_dir)

            inventory_path = bundle_dir / INVENTORY_FILENAME
            self.assertTrue(inventory_path.is_file())
            self.assertEqual(result.inventory_path, inventory_path)

            inventory = json.loads(inventory_path.read_text(encoding="utf-8"))
            inventory_by_path = {entry["path"]: entry for entry in inventory["files"]}

            for rel_path in WORKBENCH_RUNTIME_ASSETS:
                src_file = REPO_ROOT / rel_path
                staged_file = bundle_dir / rel_path
                self.assertTrue(staged_file.is_file(), f"Missing staged asset {rel_path}.")
                self.assertIn(rel_path, inventory_by_path, f"Missing {rel_path} in INVENTORY.json.")

                expected_size = src_file.stat().st_size
                self.assertEqual(staged_file.stat().st_size, expected_size)
                self.assertEqual(inventory_by_path[rel_path]["size_bytes"], expected_size)

            excluded_test = "apps/crew_workspace/test_workbench.py"
            self.assertFalse((bundle_dir / excluded_test).exists())
            self.assertNotIn(excluded_test, inventory_by_path)


if __name__ == "__main__":
    unittest.main()
