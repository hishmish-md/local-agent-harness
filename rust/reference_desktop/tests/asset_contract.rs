use crew_reference_desktop::assets::{route, Asset};

#[test]
fn serves_only_the_canonical_origin_and_exact_asset_paths() {
    assert_eq!(route("https://crew.local/index.html"), Some(Asset::Index));
    assert_eq!(
        route("https://crew.local/workbench.css"),
        Some(Asset::WorkbenchCss)
    );
    for url in [
        "http://crew.local/index.html",
        "https://crew.local.evil.invalid/index.html",
        "https://crew.local:443/index.html",
        "https://evil.invalid/index.html",
        "https://crew.local/../index.html",
        "https://crew.local/%69ndex.html",
        "https://crew.local/index.html?x",
        "file:///index.html",
        "https://crew.local/not-in-manifest.js",
    ] {
        assert_eq!(route(url), None, "{url}");
    }
}
