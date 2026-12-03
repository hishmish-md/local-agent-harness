//! Read-only native receipt presentation, independent of the controller.
mod dialog;
pub(crate) use dialog::{activate_opener, filter};
#[cfg(test)]
mod tests;

use crate::receipt_file::ReceiptDigest;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::HWND;

const SEATS: [&str; 4] = ["Coder", "Chief", "Researcher", "Auditor"];
const UNKNOWN_IDENTITY: &str = "Seat and run ID not recorded for this file.";

pub(crate) const SAMPLE_BUTTON: usize = 422;
pub(crate) const SAVED_BUTTON: usize = 203;

pub(crate) unsafe fn show_sample(owner: HWND) {
    dialog::show(owner, SAMPLE_BUTTON, &View::sample());
}

pub(crate) unsafe fn show_saved(
    owner: HWND,
    path: Option<&Path>,
    selected: usize,
    origin: Option<(usize, &Saved)>,
) {
    let view = path
        .and_then(|p| {
            let (summary, digest, file_id) = crate::receipt_file::read_evidence(p).ok()?;
            if origin.is_some_and(|(_, s)| s.digest != digest) {
                return None;
            }
            let recovered =
                file_id.and_then(|id| crate::receipt_file::origin::lookup(p, digest, id));
            if recovered
                .as_ref()
                .is_some_and(|(seat, _)| *seat != selected)
            {
                return None;
            }
            let context = recovered.map(|(seat, run)| {
                (
                    seat,
                    Saved {
                        path: p.to_owned(),
                        digest,
                        run_id: Some(run),
                    },
                )
            });
            Some(View::saved(
                summary,
                digest,
                context.as_ref().map(|(seat, s)| (*seat, s)),
            ))
        })
        .unwrap_or_else(View::unavailable);
    dialog::show(owner, SAVED_BUTTON, &view);
}

#[derive(Clone)]
pub(crate) struct Saved {
    pub path: PathBuf,
    pub digest: ReceiptDigest,
    pub run_id: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct View {
    title: &'static str,
    body: String,
}

impl View {
    fn sample() -> Self {
        Self {
            title: "Sample Stop receipt",
            body: concat!(
                "Sample only — not a receipt from your session.\nOffline simulation.\n\n",
                "1. Stop requested; not confirmed. Only the first step was dispatched. ",
                "Current activity unknown. Completion not reported.\n\n",
                "2. Stop confirmed. Only the first step was dispatched. ",
                "Current activity unknown. Completion not reported."
            )
            .into(),
        }
    }

    fn unavailable() -> Self {
        Self {
            title: "Saved run receipt",
            body: "Receipt unavailable. No result shown.".into(),
        }
    }

    fn saved(summary: String, digest: ReceiptDigest, origin: Option<(usize, &Saved)>) -> Self {
        let identity = match origin {
            Some((_, saved)) if saved.digest != digest => return Self::unavailable(),
            Some((i, saved)) => match (SEATS.get(i), saved.run_id.as_deref()) {
                (Some(seat), Some(run)) => format!("Seat: {seat}\nRun ID: {run}"),
                _ => UNKNOWN_IDENTITY.into(),
            },
            None => UNKNOWN_IDENTITY.into(),
        };
        Self {
            title: "Saved run receipt",
            body: format!("Read-only saved receipt · Offline simulation.\n{identity}\n\n{summary}"),
        }
    }
}
