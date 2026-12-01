//! Exact Build 23 URL allowlist and pinned bytes; no request path reaches the filesystem.
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

pub const ORIGIN: &str = "https://crew.local";
pub const ENTRY: &str = "https://crew.local/index.html";
macro_rules! assets {
    ($( $variant:ident => ($name:literal, $kind:literal, $digest:literal) ),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #[repr(usize)]
        pub enum Asset { $( $variant ),+ }
        const ALL: &[Asset] = &[ $( Asset::$variant ),+ ];
        impl Asset {
            pub const fn name(self) -> &'static str { match self { $( Self::$variant => $name ),+ } }
            pub const fn mime(self) -> &'static str { match self { $( Self::$variant => $kind ),+ } }
            const fn digest(self) -> &'static str { match self { $( Self::$variant => $digest ),+ } }
        }
    };
}
assets! {
    Index => ("index.html", "text/html; charset=utf-8", "2b266f27632864101fc0a7d7cda5ec057b4e6706afe4120709436a54dfd9fa71"),
    Receipt => ("sample-stop-receipt.html", "text/html; charset=utf-8", "321b36ce92a5c4bc7db9a247ef77b172d42fabd5aa5b2700b6ee2e72d0d88207"),
    BotsCss => ("bots.css", "text/css; charset=utf-8", "c979e6f9520bde91bf8476ab7006fbcc9c1fc0aad3a90759afb76205eae76363"),
    PlannerCss => ("planner.css", "text/css; charset=utf-8", "cb5f18dd83d0a185c1cbd312354191acbe724a711214f71cc2282dae00626eb2"),
    ShellCss => ("shell.css", "text/css; charset=utf-8", "f7e07a45d90e81d754ee931e86016ce61c341b01b7473d2d3ce0ab79174e5819"),
    WorkbenchCss => ("workbench.css", "text/css; charset=utf-8", "bdbdf2d2d945c4396562047c5c70a3dcbb2f15b50ef6c3a1f1a16b98fac1a444"),
    Bots => ("bots.js", "text/javascript; charset=utf-8", "f5571438922645f9fc9d1f8346c762c5a4f34d2671b99e807473cb82790bbd00"),
    Model => ("model.js", "text/javascript; charset=utf-8", "950f0dcef74e2f8f001c7f959b77192471623825c59d412ee3e69db1e45c2da5"),
    Planner => ("planner.js", "text/javascript; charset=utf-8", "c59fafee8ebe5642df535116e549a2c00ef755dcd541ec8c865cde9e8282c68a"),
    Roadmap => ("roadmap.js", "text/javascript; charset=utf-8", "b31bc09afa0d32177968c95cab406191402a5c2aa7928fdc4557ff929490a49e"),
    Tint => ("tint.js", "text/javascript; charset=utf-8", "457b3890a90b352ba8b2cfc914fa0feb81f70b86632b7cb2faf3c72df4acad02"),
    Workbench => ("workbench.js", "text/javascript; charset=utf-8", "accf8bbd4cadfb674afd79b96a1d11a5090cce4735de9e6d350a21975c74c091"),
    WorkbenchData => ("workbench_data.js", "text/javascript; charset=utf-8", "6fe9ab3605e2fa78351fe873371f3143398f3a9d3a81ad3a08db8c7830c03524"),
    Workspace => ("workspace.js", "text/javascript; charset=utf-8", "3457ec20b313814521976cfb2bdb0e61c0f4ca94ff3632828953e1484526fb39"),
}

pub fn route(url: &str) -> Option<Asset> {
    let name = url.strip_prefix(ORIGIN)?.strip_prefix('/')?;
    ALL.iter().copied().find(|asset| asset.name() == name)
}

pub struct VerifiedUi(Vec<Vec<u8>>);
impl VerifiedUi {
    pub fn load(dir: &Path) -> io::Result<Self> {
        use std::io::Read;
        let mut all = Vec::new();
        for &asset in ALL {
            let path = dir.join(asset.name());
            let mut data = Vec::new();
            fs::File::open(path)?.take(262_145).read_to_end(&mut data)?;
            if format!("{:x}", Sha256::digest(&data)) != asset.digest() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Build 23 asset differs: {}", asset.name()),
                ));
            }
            all.push(data);
        }
        Ok(Self(all))
    }
    pub fn bytes(&self, asset: Asset) -> &[u8] {
        &self.0[asset as usize]
    }
}
