//! Authenticated, tool-free Ask rejected by our own loopback server.
//! Only a verified, isolated rejection may produce a public receipt.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime},
};

use keelshell_ai::{
    LocalAgentKind, LocalAgentVersion, LocalAskDiagnostic, LocalAskErrorKind, LocalAskStage,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::LOGIN_CANARY;

const DIRECTORY: &str = "KEELSHELL_CLI_FIXTURE_DENIAL_DIR";
const INNER: &str = "denial.json";

pub(super) fn check_mode(denied: bool, child: bool) {
    assert_eq!(std::env::var_os(DIRECTORY).is_some(), denied && !child);
    if denied {
        assert_eq!(
            std::env::var_os("KEELSHELL_OWNED_CLI_CASE").is_some(),
            child
        );
        assert!(std::env::var_os(super::EARLY_RECEIPTS).is_none());
        assert!(std::env::var_os("KEELSHELL_CLI_FIXTURE_RECEIPT_DIR").is_none());
        assert!(std::env::var_os("KEELSHELL_LOCAL_AGENT_PATH").is_none());
        if child {
            let cwd = std::env::current_dir().unwrap();
            let home = PathBuf::from(std::env::var_os("HOME").unwrap());
            assert!(
                home.canonicalize().unwrap() == cwd.join("fixture-home").canonicalize().unwrap()
            );
            let tmp = PathBuf::from(std::env::var_os("TMPDIR").unwrap());
            assert!(tmp.canonicalize().unwrap() == cwd.join("tmp").canonicalize().unwrap());
        }
    }
}

pub(super) fn fixture() -> TempDir {
    let cwd = std::env::current_dir().unwrap();
    let directory = PathBuf::from(std::env::var_os(DIRECTORY).unwrap());
    assert!(directory.is_absolute() && metadata(&directory).is_dir());
    // Windows canonicalization may add a verbatim path prefix. Compare like
    // with like, then keep ordinary paths for the CLI and its child process.
    assert!(directory.canonicalize().unwrap() == cwd.join("receipts").canonicalize().unwrap());
    for name in ["home", "temp", "receipts"] {
        let path = cwd.join(name);
        assert!(metadata(&path).is_dir());
        assert!(fs::read_dir(path).unwrap().next().is_none());
    }
    tempfile::tempdir_in(cwd.join("temp")).unwrap()
}

// A second connection is a failure even if it was queued before Ask
// completed. Never read a retry or infer success from a server timeout.
pub(super) fn reject(
    kind: LocalAgentKind,
    mut stream: TcpStream,
    listener: &TcpListener,
    ending: &AtomicBool,
    deadline: Instant,
) -> io::Result<bool> {
    let body = match kind {
        LocalAgentKind::Codex => {
            r#"{"error":{"message":"Request denied","type":"invalid_request_error","code":"invalid_api_key","param":null}}"#
        }
        LocalAgentKind::ClaudeCode => {
            r#"{"type":"error","error":{"type":"authentication_error","message":"Request denied"}}"#
        }
    };
    write!(
        stream,
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()?;
    drop(stream);
    loop {
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let finalized = ending.load(Ordering::Acquire);
        match listener.accept() {
            Ok(_) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if finalized {
                    return Ok(false);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}

pub(super) struct Evidence<'a> {
    pub(super) requests: &'a [Value],
    pub(super) status: Result<(), LocalAskErrorKind>,
    pub(super) stages: &'a [LocalAskStage],
    pub(super) diagnostics: &'a [LocalAskDiagnostic],
    pub(super) cancelled: bool,
    pub(super) text_absent: bool,
    pub(super) scratch_empty: bool,
}

#[derive(Serialize, Deserialize, PartialEq)]
enum Classification {
    InferenceFailed,
    OtherError,
    UnexpectedSuccess,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    posts: usize,
    health_probes: usize,
    explicit_auth: bool,
    reviewed_input: bool,
    status_401_written: bool,
    additional_connection: bool,
    classification: Classification,
    cancellation_requested: bool,
    text_absent: bool,
    protocol_started: bool,
    protocol_completed: bool,
    stages_valid: bool,
    result_and_close_confirmed: bool,
    scratch_empty: bool,
}

impl Observation {
    fn accepted(&self, kind: LocalAgentKind) -> bool {
        self.posts == 1
            && self.health_probes <= usize::from(kind == LocalAgentKind::ClaudeCode)
            && self.explicit_auth
            && self.reviewed_input
            && self.status_401_written
            && !self.additional_connection
            && self.classification == Classification::InferenceFailed
            && !self.cancellation_requested
            && self.text_absent
            && !self.protocol_completed
            && self.stages_valid
            && self.result_and_close_confirmed
            && self.scratch_empty
    }
}

impl Evidence<'_> {
    fn observe(&self) -> Observation {
        // The caller has already checked the request order, endpoint, auth,
        // model, reviewed input, absence of tools and all canaries.
        let post = self.requests.last().unwrap();
        let count = |stage| self.stages.iter().filter(|seen| **seen == stage).count();
        let requests = |inference: bool| {
            self.requests
                .iter()
                .filter(|row| row["inference"] == inference)
                .count()
        };
        Observation {
            posts: requests(true),
            health_probes: requests(false),
            explicit_auth: post["auth_valid"] == true,
            reviewed_input: post["reviewed_input_valid"] == true,
            status_401_written: post["status_401_written"] == true,
            additional_connection: post["additional_connection"] != false,
            classification: match self.status {
                Err(LocalAskErrorKind::InferenceFailed) => Classification::InferenceFailed,
                Err(_) => Classification::OtherError,
                Ok(()) => Classification::UnexpectedSuccess,
            },
            cancellation_requested: self.cancelled,
            text_absent: self.text_absent,
            protocol_started: count(LocalAskStage::ProtocolStarted) == 1,
            protocol_completed: count(LocalAskStage::ProtocolCompleted) > 0,
            stages_valid: LocalAskStage::ALL.into_iter().all(|stage| match stage {
                LocalAskStage::ProtocolStarted => count(stage) <= 1,
                LocalAskStage::ProtocolCompleted => count(stage) == 0,
                _ => count(stage) == 1,
            }),
            result_and_close_confirmed: self.diagnostics
                == [
                    LocalAskDiagnostic::ResultBeforeClose {
                        result: self.status,
                    },
                    LocalAskDiagnostic::CloseResult { result: Ok(()) },
                ],
            scratch_empty: self.scratch_empty,
        }
    }

    pub(super) fn record(&self, kind: LocalAgentKind, version: LocalAgentVersion) {
        let observed = self.observe();
        assert!(
            observed.accepted(kind),
            "invalid denial or incomplete cleanup"
        );
        let parts = [version.major(), version.minor(), version.patch()];
        write_new(Path::new(INNER), &(parts, observed));
    }
}

fn write_new(path: &Path, value: &impl Serialize) {
    let mut file = File::create_new(path).unwrap();
    file.write_all(&serde_json::to_vec(value).unwrap()).unwrap();
    file.sync_all().unwrap();
}

fn metadata(path: &Path) -> fs::Metadata {
    let data = fs::symlink_metadata(path).unwrap();
    assert!(!data.is_symlink());
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        assert_eq!(data.file_attributes() & 0x400, 0); // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(unix)]
    if data.is_file() {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(data.nlink(), 1);
    }
    data
}

#[derive(PartialEq, Eq)]
struct Identity {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    inode: (u64, u64, i64, i64, u32),
    #[cfg(windows)]
    attributes: (u64, u32),
}

fn identity(data: &fs::Metadata) -> Identity {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt;

    Identity {
        size: data.len(),
        modified: data.modified().unwrap(),
        #[cfg(unix)]
        inode: (
            data.dev(),
            data.ino(),
            data.ctime(),
            data.ctime_nsec(),
            data.mode(),
        ),
        #[cfg(windows)]
        attributes: (data.creation_time(), data.file_attributes()),
    }
}

enum Expected<'a> {
    Directory(usize),
    Text(&'a str),
}

struct Entry<'a> {
    path: PathBuf,
    file: File,
    initial: Identity,
    expected: Expected<'a>,
}

impl<'a> Entry<'a> {
    fn new(path: PathBuf, expected: Expected<'a>) -> Self {
        let data = metadata(&path);
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(nix::libc::O_NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Keep the original entry open without DELETE sharing. Timestamps
            // alone are not a file identity. Reads and writes remain allowed.
            options
                .share_mode(0x1 | 0x2)
                .custom_flags(0x0200_0000 | 0x0020_0000);
        }
        let file = options.open(&path).unwrap();
        let initial = identity(&data);
        assert!(initial == identity(&file.metadata().unwrap()));
        Self {
            path,
            file,
            initial,
            expected,
        }
    }

    fn verify(&self) {
        let current = metadata(&self.path);
        assert!(self.initial == identity(&current));
        assert!(self.initial == identity(&self.file.metadata().unwrap()));
        match self.expected {
            Expected::Directory(count) => {
                assert!(current.is_dir());
                assert_eq!(fs::read_dir(&self.path).unwrap().count(), count);
            }
            Expected::Text(expected) => {
                assert!(current.is_file());
                let mut found = Vec::new();
                (&self.file)
                    .take(expected.len() as u64 + 1)
                    .read_to_end(&mut found)
                    .unwrap();
                assert!(found == expected.as_bytes());
            }
        }
    }
}

pub(super) struct Login<'a> {
    kind: LocalAgentKind,
    entries: Vec<Entry<'a>>,
}

impl<'a> Login<'a> {
    pub(super) fn capture(
        kind: LocalAgentKind,
        home: &Path,
        seeded: &'a [(PathBuf, String); 3],
    ) -> Self {
        let mut entries = vec![
            Entry::new(home.to_owned(), Expected::Directory(2)),
            Entry::new(home.join(".codex"), Expected::Directory(2)),
            Entry::new(home.join(".claude"), Expected::Directory(3)),
            Entry::new(home.join(".codex/AGENTS.md"), Expected::Text(LOGIN_CANARY)),
            Entry::new(home.join(".claude/CLAUDE.md"), Expected::Text(LOGIN_CANARY)),
        ];
        for (path, text) in seeded {
            entries.push(Entry::new(path.clone(), Expected::Text(text)));
        }
        Self { kind, entries }
    }

    pub(super) fn finish(self, root: TempDir) {
        for entry in &self.entries {
            entry.verify();
        }
        drop(self.entries); // Release Windows handles before removing the synthetic root.
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
        let temp = root.path().join("tmp");
        assert!(metadata(&temp).is_dir() && fs::read_dir(temp).unwrap().next().is_none());
        let inner = root.path().join(INNER);
        let info = metadata(&inner);
        assert!(info.is_file() && info.len() < 4096);
        let (version, observed): ([u32; 3], Observation) =
            serde_json::from_slice(&fs::read(inner).unwrap())
                .unwrap_or_else(|_| panic!("invalid denial evidence"));
        let kind = self.kind;
        assert!(observed.accepted(kind));
        let path = root.path().to_owned();
        root.close().unwrap();
        assert!(!path.try_exists().unwrap());
        let directory = std::env::current_dir().unwrap().join("receipts");
        assert!(
            metadata(&directory).is_dir() && fs::read_dir(&directory).unwrap().next().is_none()
        );
        let [major, minor, patch] = version;
        write_new(
            &directory.join(format!("{kind:?}-isolated-denied.json")),
            &json!({
                "kind":format!("{kind:?}"),
                "probe_version":format!("{major}.{minor}.{patch}"),
                "observed":observed,
                "synthetic_login_unchanged":true,
                "temporary_empty":true,
                "outer_root_removed":true,
            }),
        );
    }
}

// Part of the default authentication test. No client, socket or account needed.
pub(super) fn check_rejection_evidence() {
    use LocalAgentKind::{ClaudeCode, Codex};
    use LocalAskStage::{ProtocolCompleted, ProtocolStarted};

    let post = json!({
        "inference":true,"auth_valid":true,"reviewed_input_valid":true,
        "status_401_written":true,"additional_connection":false,
    });
    let status = Err(LocalAskErrorKind::InferenceFailed);
    let diagnostics = [
        LocalAskDiagnostic::ResultBeforeClose { result: status },
        LocalAskDiagnostic::CloseResult { result: Ok(()) },
    ];
    let mandatory: Vec<_> = LocalAskStage::ALL
        .into_iter()
        .filter(|s| !matches!(s, ProtocolStarted | ProtocolCompleted))
        .collect();
    let mut evidence = Evidence {
        requests: std::slice::from_ref(&post),
        status,
        stages: &mandatory,
        diagnostics: &diagnostics,
        cancelled: false,
        text_absent: true,
        scratch_empty: true,
    };
    assert!(evidence.observe().accepted(Codex));
    let started = [mandatory.as_slice(), &[ProtocolStarted]].concat();
    evidence.stages = &started;
    assert!(evidence.observe().accepted(ClaudeCode));
    let probes = [json!({"inference":false}), post.clone()];
    evidence.requests = &probes;
    assert!(evidence.observe().accepted(ClaudeCode));
    assert!(!evidence.observe().accepted(Codex));
    let reject = |sample: Evidence<'_>| assert!(!sample.observe().accepted(Codex));
    evidence.requests = std::slice::from_ref(&post);
    let duplicate = [post.clone(), post.clone()];
    reject(Evidence {
        requests: &duplicate,
        ..evidence
    });
    for (field, value) in [
        ("status_401_written", false),
        ("additional_connection", true),
        ("auth_valid", false),
        ("reviewed_input_valid", false),
    ] {
        let mut bad = post.clone();
        bad[field] = json!(value);
        let requests = std::slice::from_ref(&bad);
        reject(Evidence {
            requests,
            ..evidence
        });
    }
    for status in [
        Ok(()),
        Err(LocalAskErrorKind::ProcessFailed),
        Err(LocalAskErrorKind::CleanupFailed),
        Err(LocalAskErrorKind::Cancelled),
    ] {
        let events = [
            LocalAskDiagnostic::ResultBeforeClose { result: status },
            LocalAskDiagnostic::CloseResult { result: Ok(()) },
        ];
        reject(Evidence {
            status,
            diagnostics: &events,
            ..evidence
        });
    }
    for bad in [ProtocolCompleted, ProtocolStarted] {
        let invalid = [started.as_slice(), &[bad]].concat();
        reject(Evidence {
            stages: &invalid,
            ..evidence
        });
    }
    reject(Evidence {
        cancelled: true,
        ..evidence
    });
    reject(Evidence {
        text_absent: false,
        ..evidence
    });
    reject(Evidence {
        scratch_empty: false,
        ..evidence
    });
    reject(Evidence {
        diagnostics: &diagnostics[..1],
        ..evidence
    });
    reject(Evidence {
        stages: &started[1..],
        ..evidence
    });
}
