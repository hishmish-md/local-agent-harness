use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const PACK: &[u8] = include_bytes!("../fixtures/four_seat.v1.tsv");
const EXPECTED: &str = include_str!("../fixtures/seat-b.view.v1.tsv");
const REFUSAL: &[u8] = b"Receipt replay unavailable.\n";
const PRIVATE: &str = "synthetic-do-not-echo";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Temp(PathBuf);

impl Temp {
    fn new() -> Self {
        loop {
            let dir = std::env::temp_dir().join(format!(
                "receipt-inspect-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(err) => panic!("failed to create QA scratch directory: {err}"),
            }
        }
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn inspect(cwd: &Path, path: &Path, seat: &str, run: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rust_receipt_replay"))
        .current_dir(cwd)
        .arg("--inspect")
        .arg(path)
        .args([seat, run])
        .output()
        .unwrap()
}

fn assert_refused(out: Output) {
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, REFUSAL);
    assert!(out.stderr.is_empty());
}

#[test]
fn reopen_in_separate_processes_preserves_record_and_sentinel() {
    let dir = Temp::new();
    let record = dir.0.join(format!("{PRIVATE}.tsv"));
    let sentinel = dir.0.join("preexisting-sentinel");
    fs::write(&record, PACK).unwrap();
    fs::write(&sentinel, b"do not overwrite").unwrap();
    for path in [record.as_path(), Path::new(record.file_name().unwrap())] {
        let out = inspect(&dir.0, path, "seat-b", "run-shared");
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(out.stdout, EXPECTED.replace("\r\n", "\n").as_bytes());
        assert!(out.stderr.is_empty());
        assert_eq!(fs::read(&record).unwrap(), PACK);
        assert_eq!(fs::read(&sentinel).unwrap(), b"do not overwrite");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }
}

#[test]
fn refuse_missing_truncated_wrong_version_identity_utf8_and_oversize_without_echo() {
    let dir = Temp::new();
    let path = dir.0.join(format!("{PRIVATE}.tsv"));
    assert_refused(inspect(&dir.0, &path, "seat-b", "run-shared"));
    assert!(!path.exists());
    assert_refused(inspect(&dir.0, &dir.0, "seat-b", "run-shared"));
    fs::write(&path, PACK).unwrap();
    assert_refused(inspect(&dir.0, &path, "seat-b", PRIVATE));
    assert_refused(inspect(&dir.0, &path, "seat-a", "run-d"));
    let good = std::str::from_utf8(PACK).unwrap();
    let without_footer = good.split("end.receipt-replay.v1").next().unwrap();
    let mut malformed = PACK.to_vec();
    malformed[0] = 0xff;
    for data in [
        PACK[..PACK.len() - 1].to_vec(),
        without_footer.as_bytes().to_vec(),
        good.replacen("receipt-replay.v1", "receipt-replay.v99", 1).into_bytes(),
        malformed,
        format!("receipt-replay.v1\n1\tseat-b\trun-shared\trun_started\t{PRIVATE}\nend.receipt-replay.v1\n").into_bytes(),
        vec![b'x'; rust_receipt_replay::MAX_RECORD_BYTES + 1],
    ] {
        fs::write(&path, &data).unwrap();
        assert_refused(inspect(&dir.0, &path, "seat-b", "run-shared"));
        assert_eq!(fs::read(&path).unwrap(), data);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }
}
