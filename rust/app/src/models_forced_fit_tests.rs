use super::*;

#[test]
fn models_cli_and_footer_fit_above_roadmap_at_120_dpi() {
    unsafe {
        let dc = Measure(CreateCompatibleDC(null_mut()));
        for (dpi, width, height, wide, expected_cli) in [
            (96, 744, 481, false, None),
            (120, 760, 560, false, None),
            (120, 932, 603, false, Some(Rect::new(276, 435, 637, 46))),
            (120, 1440, 1000, true, Some(Rect::new(304, 761, 1104, 137))),
        ] {
            let mut l = Layout::new(width, height, false);

            assert_eq!(
                l.left, 276,
                "Models must preserve the expanded navigation rail"
            );
            assert_eq!(
                l.chrome()[7].1.h,
                71,
                "preserve the multiline operator status"
            );
            assert!(l.rail(0).right() <= l.left);
            assert!(l.chrome()[7].1.bottom() <= l.top);
            if wide {
                l.top = 52;
            }
            l.bottom -= crate::roadmap_ui::layout::compute_band(l.left, l.right, height, dpi).0;
            let text = |id| {
                match id {
                    600 => "Readiness: Not checked. Run Check readiness to inspect local files and backend.",
                    601 => "SHA-256 Pin:",
                    603 => "Mode:",
                    605 => "Manifest JSON",
                    607 => "Check Manifest Policy",
                    608 => "Reset Sample",
                    610 => "Release Manifest Pin",
                    611 => "Check readiness",
                    612 => "Cancel check",
                    613 => "Embedded Gemma Runtime",
                    614 => "Browser Network Isolation",
                    615 => "Fail-closed",
                    616 => "Local QAT probe",
                    617 => "Fixture only",
                    619 => "Offline Startup Check CLI",
                    620 => "python -B -m workstreams.inference.model_startup_check --help\r\npython -B -m apps.employee_preview --scenario normal-mode-blocked --json",
                    623 => "Policy shape only; file identity is not verified.",
                    624 => "Use Check readiness for the local runtime status.",
                    625 => "Offline fixture; no browser session started.",
                    626 => "Policy diagnostics",
                    627 => "Parsed manifest",
                    _ => "Native",
                }
            };
            let measure = |id, w| dc.text(id, dpi, text(id), w);
            let token = dc.text(609, dpi, "manifest_pin_missing", i32::MAX).0;
            let (p, extent) = document(&l, dpi, wide, measure, token);
            assert_eq!(extent > 0, expected_cli.is_none());
            let cli = p.items.iter().find(|(id, _)| *id == 620).unwrap().1;
            println!(
                "{width}x{height}: CLI {cli:?}, bottom {}; Models bottom {}",
                cli.bottom(),
                l.bottom
            );
            // At the forced size a native edit can scroll, but at least one
            // complete design-font line must fit without font fallback.
            assert!(cli.h >= dc.text(620, dpi, "M", i32::MAX).1 + 4);
            if let Some(expected) = expected_cli {
                assert_eq!(cli, expected);
            }
            for (id, r) in p.items {
                assert!(
                    r.y >= l.top && r.bottom() - extent <= l.bottom,
                    "{width}x{height} {id}: {r:?} outside {}..{}",
                    l.top,
                    l.bottom
                );
            }
        }
    }
}
