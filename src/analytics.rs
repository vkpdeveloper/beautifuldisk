//! Anonymous usage counts, crash reports and feedback, sent to PostHog.
//!
//! Only builds made with `POSTHOG_API_KEY` set send anything. Without it
//! (development builds, forks) nothing here starts a thread or touches the
//! network.
//!
//! Every event carries a random id made on first launch and the device
//! details below: app version, system and version, CPU, Mac model or Linux
//! distribution, and disk size. Never paths, file or folder names, or user
//! and host names. `$ip` is sent as a placeholder so PostHog doesn't store
//! the real one, and location lookup is turned off.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::disk;

const KEY: Option<&str> = option_env!("POSTHOG_API_KEY");
const HOST: Option<&str> = option_env!("POSTHOG_HOST");

/// How long an event waits for others to share its request.
const BATCH_WAIT: Duration = Duration::from_secs(10);
const BATCH_MAX: usize = 50;
/// How long quitting, or a crash, waits for queued events to go.
const FLUSH_WAIT: Duration = Duration::from_secs(2);

pub type Props = Map<String, Value>;

struct Client {
    key: &'static str,
    id: String,
    device: Props,
    queue: Mutex<Sender<Message>>,
}

enum Message {
    Event(Value),
    /// Send what is queued now, then say so.
    Flush(Sender<()>),
}

static CLIENT: OnceLock<Client> = OnceLock::new();
/// The "Share anonymous usage data" setting. Feedback goes either way.
static SHARING: AtomicBool = AtomicBool::new(true);

/// Starts the sender and the crash reporter. Does nothing without a key.
/// `sharing` is the saved "Share anonymous usage data" setting.
pub fn init(sharing: bool) {
    let Some(key) = KEY.filter(|key| !key.is_empty()) else {
        return;
    };
    let Some(id) = device_id() else {
        return;
    };
    SHARING.store(sharing, Relaxed);
    let (queue, events) = mpsc::channel();
    let client = Client {
        key,
        id,
        device: device(),
        queue: Mutex::new(queue),
    };
    if CLIENT.set(client).is_err() {
        return;
    }
    thread::Builder::new()
        .name("analytics".into())
        .spawn(move || send_loop(key, events))
        .ok();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report_panic(info);
        previous(info);
    }));
}

/// Whether this build can send anything at all.
pub fn available() -> bool {
    CLIENT.get().is_some()
}

pub fn sharing() -> bool {
    SHARING.load(Relaxed)
}

/// Follows the setting. Saving it is up to [`crate::settings`].
pub fn set_sharing(on: bool) {
    SHARING.store(on, Relaxed);
}

/// Queues `event`. Returns at once; sending happens on its own thread, and
/// a failed send is dropped.
pub fn capture(event: &str, props: Props) {
    let Some(client) = CLIENT.get().filter(|_| sharing()) else {
        return;
    };
    let event = client.event(event, props);
    let _ = client.queue.lock().unwrap().send(Message::Event(event));
}

/// The window opening for the user, counted as an active user. Also sets
/// the device details and `settings` on the person, so people can be
/// counted by system, model or what they turned on.
pub fn app_opened(settings: Props, launched_at_login: bool) {
    let Some(client) = CLIENT.get() else {
        return;
    };
    let mut person = client.device.clone();
    person.extend(settings);
    let mut props = Props::new();
    props.insert("launched_at_login".into(), launched_at_login.into());
    props.insert("$set".into(), person.into());
    capture("app_opened", props);
}

/// Sets properties on the person, like the settings after a change.
pub fn set_person(props: Props) {
    let mut event = Props::new();
    event.insert("$set".into(), props.into());
    capture("$set", event);
}

/// Sends what is queued and waits for it, up to [`FLUSH_WAIT`].
pub fn flush() {
    let Some(client) = CLIENT.get() else {
        return;
    };
    let (done, wait) = mpsc::channel();
    // try_lock: a panic while the queue is locked must not deadlock here.
    let Ok(queue) = client.queue.try_lock() else {
        return;
    };
    if queue.send(Message::Flush(done)).is_ok() {
        drop(queue);
        let _ = wait.recv_timeout(FLUSH_WAIT);
    }
}

/// The feedback survey in PostHog, an API survey: the app draws the form and
/// PostHog only stores the answers.
const SURVEY: &str = "01a24100-9b91-0000-118f-6b327356d71e";

/// The survey's questions as (id, text), copied from PostHog. Answers are
/// keyed by these ids, so keep them in step with the survey there.
const RATING_QUESTION: (&str, &str) = (
    "035c350b-a364-43d0-9ac4-c0f88e1aa6ae",
    "How likely are you to recommend Beautiful Disk?",
);
const IMPROVE_QUESTION: (&str, &str) = (
    "cd6f1ce0-ecdd-4f39-bc55-33a954cd203e",
    "What can we do to improve it?",
);
const PROBLEM_QUESTION: (&str, &str) = (
    "869f6ddd-1799-4703-94bc-bf3bbf167791",
    "Describe the problem",
);

/// The rating question's scale, as set on the survey. PostHog's number
/// scales are `0..=10`, `1..=5` and `1..=7`.
pub const RATINGS: std::ops::RangeInclusive<u8> = 0..=10;

/// One response to the survey. Empty answers are left out.
#[derive(Default)]
pub struct Response {
    pub rating: Option<u8>,
    pub improve: String,
    pub problem: String,
}

impl Response {
    pub fn is_empty(&self) -> bool {
        self.rating.is_none() && self.improve.is_empty() && self.problem.is_empty()
    }
}

/// A survey form showing, for the survey's response rate. Usage data, so
/// it follows the setting.
pub fn survey_shown() {
    let mut props = Props::new();
    props.insert("$survey_id".into(), SURVEY.into());
    capture("survey shown", props);
}

/// A survey form going away unanswered.
pub fn survey_dismissed() {
    let mut props = Props::new();
    props.insert("$survey_id".into(), SURVEY.into());
    capture("survey dismissed", props);
}

/// Sends a survey response right away, even with usage data off. Blocks,
/// so call it off the UI thread. False if it didn't go.
pub fn send_survey(response: &Response) -> bool {
    let Some(client) = CLIENT.get() else {
        return false;
    };
    let Some(submission) = random_id() else {
        return false;
    };
    let mut props = answers(response);
    props.insert("$survey_id".into(), SURVEY.into());
    // One per send, so PostHog counts each response once.
    props.insert("$survey_submission_id".into(), submission.into());
    props.insert("$survey_completed".into(), true.into());
    post(client.key, vec![client.event("survey sent", props)])
}

/// The answers, keyed by question id, plus the question list PostHog uses
/// to label them.
fn answers(response: &Response) -> Props {
    let questions = [RATING_QUESTION, IMPROVE_QUESTION, PROBLEM_QUESTION]
        .map(|(id, question)| json!({"id": id, "question": question}));
    let mut props = Props::new();
    props.insert("$survey_questions".into(), questions.to_vec().into());
    if let Some(rating) = response.rating {
        props.insert(response_key(RATING_QUESTION), rating.into());
    }
    for (question, text) in [
        (IMPROVE_QUESTION, &response.improve),
        (PROBLEM_QUESTION, &response.problem),
    ] {
        if !text.is_empty() {
            props.insert(response_key(question), text.as_str().into());
        }
    }
    props
}

fn response_key((id, _): (&str, &str)) -> String {
    format!("$survey_response_{id}")
}

/// Whether the one-time rating prompt has been shown on this computer.
pub fn survey_asked() -> bool {
    dir().join("survey-asked").exists()
}

pub fn mark_survey_asked() {
    let _ = fs::create_dir_all(dir()).and_then(|_| fs::write(dir().join("survey-asked"), ""));
}

impl Client {
    fn event(&self, event: &str, props: Props) -> Value {
        let mut properties = self.device.clone();
        properties.extend(props);
        properties.insert("$lib".into(), "beautifuldisk".into());
        // A placeholder, so PostHog keeps it instead of the request's address.
        properties.insert("$ip".into(), "0.0.0.0".into());
        properties.insert("$geoip_disable".into(), true.into());
        json!({
            "event": event,
            "distinct_id": self.id,
            "timestamp": now_utc(),
            "properties": properties,
        })
    }
}

fn send_loop(key: &'static str, events: Receiver<Message>) {
    let mut batch = Vec::new();
    let mut deadline: Option<Instant> = None;
    loop {
        let message = match deadline {
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(at) => events.recv_timeout(at.saturating_duration_since(Instant::now())),
        };
        match message {
            Ok(Message::Event(event)) => {
                batch.push(event);
                deadline.get_or_insert_with(|| Instant::now() + BATCH_WAIT);
                if batch.len() < BATCH_MAX {
                    continue;
                }
            }
            Ok(Message::Flush(done)) => {
                if !batch.is_empty() {
                    post(key, std::mem::take(&mut batch));
                }
                deadline = None;
                let _ = done.send(());
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        post(key, std::mem::take(&mut batch));
        deadline = None;
    }
}

fn post(key: &str, batch: Vec<Value>) -> bool {
    let body = json!({ "api_key": key, "batch": batch }).to_string();
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .new_agent();
    agent
        .post(format!("{}/batch/", host().trim_end_matches('/')))
        .header("Content-Type", "application/json")
        .send(&body)
        .is_ok()
}

fn host() -> &'static str {
    HOST.filter(|host| !host.is_empty())
        .unwrap_or("https://us.i.posthog.com")
}

/// A PostHog error tracking event for a panic, sent before the app goes.
fn report_panic(info: &std::panic::PanicHookInfo) {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".into());
    let frames: Vec<Value> = info
        .location()
        .map(|at| {
            let file = source_file(at.file());
            json!({
                "platform": "custom",
                "lang": "rust",
                "function": "panic",
                "filename": file,
                "lineno": at.line(),
                "colno": at.column(),
                "in_app": file.starts_with("src/"),
                "resolved": true,
            })
        })
        .into_iter()
        .collect();
    let mut props = Props::new();
    props.insert(
        "$exception_list".into(),
        json!([{
            "type": "panic",
            "value": scrub(&message, &disk::home().to_string_lossy()),
            "mechanism": { "type": "generic", "handled": false },
            "stacktrace": { "type": "raw", "frames": frames },
        }]),
    );
    props.insert("$exception_level".into(), "fatal".into());
    capture("$exception", props);
    flush();
}

/// Puts `~` in place of the home folder, so a path in a message doesn't
/// carry the user's name.
fn scrub(text: &str, home: &str) -> String {
    if home.len() < 2 {
        return text.to_string();
    }
    text.replace(home, "~")
}

/// A panic's source file without the build machine's folders: `src/x.rs`
/// for this app, `crate-1.0/src/x.rs` for a dependency.
fn source_file(file: &str) -> &str {
    match file.find("/registry/src/") {
        Some(at) => {
            let rest = &file[at + "/registry/src/".len()..];
            // Skip the registry's own folder, like "index.crates.io-1949cf8c6b5b557f".
            rest.split_once('/').map_or(rest, |(_, path)| path)
        }
        None => file,
    }
}

/// Where the id is kept, next to the saved settings.
fn dir() -> PathBuf {
    let home = disk::home();
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/beautifuldisk")
    } else if cfg!(windows) {
        home.join(r"AppData\Local\beautifuldisk")
    } else {
        home.join(".config/beautifuldisk")
    }
}

/// A random id made once and kept. Never derived from the machine.
fn device_id() -> Option<String> {
    let path = dir().join("analytics-id");
    if let Ok(id) = fs::read_to_string(&path) {
        let id = id.trim();
        if id.len() == 36 {
            return Some(id.to_string());
        }
    }
    let id = random_id()?;
    fs::create_dir_all(dir()).ok()?;
    fs::write(&path, format!("{id}\n")).ok()?;
    Some(id)
}

/// A random UUID v4.
fn random_id() -> Option<String> {
    Some(uuid_v4(random_bytes()?))
}

#[cfg(unix)]
fn random_bytes() -> Option<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// Windows has no /dev/urandom. std seeds each `RandomState` from the
/// system's random source, which is plenty for an id.
#[cfg(windows)]
fn random_bytes() -> Option<[u8; 16]> {
    use std::hash::BuildHasher;
    let half =
        || std::collections::hash_map::RandomState::new().hash_one(std::time::SystemTime::now());
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&half().to_ne_bytes());
    bytes[8..].copy_from_slice(&half().to_ne_bytes());
    Some(bytes)
}

fn uuid_v4(mut b: [u8; 16]) -> String {
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Sent with every event, and set on the person on launch.
fn device() -> Props {
    let mut props = Props::new();
    props.insert("$app_version".into(), env!("CARGO_PKG_VERSION").into());
    props.insert("arch".into(), std::env::consts::ARCH.into());
    props.insert("disk_total_bytes".into(), disk::volume().total.into());
    #[cfg(target_os = "macos")]
    {
        props.insert("$os".into(), "macOS".into());
        if let Some(version) = sysctl("kern.osproductversion") {
            props.insert("$os_version".into(), version.into());
        }
        if let Some(model) = sysctl("hw.model") {
            props.insert("mac_model".into(), model.into());
        }
    }
    #[cfg(windows)]
    {
        props.insert("$os".into(), "Windows".into());
        if let Some((version, name)) = crate::win::os_version() {
            props.insert("$os_version".into(), version.into());
            props.insert("windows_name".into(), name.into());
        }
    }
    #[cfg(target_os = "linux")]
    {
        props.insert("$os".into(), "Linux".into());
        let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
        let field = |key: &str| {
            release.lines().find_map(|line| {
                let value = line.strip_prefix(key)?.strip_prefix('=')?;
                Some(value.trim_matches('"').to_string())
            })
        };
        if let Some(version) = field("VERSION_ID") {
            props.insert("$os_version".into(), version.into());
        }
        if let Some(name) = field("NAME") {
            props.insert("linux_distro".into(), name.into());
        }
    }
    props
}

#[cfg(target_os = "macos")]
fn sysctl(name: &str) -> Option<String> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut buf = [0u8; 64];
    let mut len = buf.len();
    // SAFETY: sysctlbyname writes at most `len` bytes into `buf`.
    let found = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if found != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&buf[..len]).ok()?;
    Some(text.to_string_lossy().into_owned())
}

/// UTC time like "2026-12-04T10:02:03Z".
#[cfg(windows)]
fn now_utc() -> String {
    let [y, mo, d, h, mi, sec] = crate::win::time_now(false);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{sec:02}Z")
}

/// UTC time like "2026-12-04T10:02:03Z".
#[cfg(unix)]
fn now_utc() -> String {
    // SAFETY: gmtime_r and strftime write only into the buffers given.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::gmtime_r(&t, &mut tm);
        let mut buf = [0u8; 32];
        let n = libc::strftime(
            buf.as_mut_ptr().cast(),
            buf.len(),
            c"%Y-%m-%dT%H:%M:%SZ".as_ptr(),
            &tm,
        );
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// Builds [`Props`] from `key => value` pairs.
macro_rules! props {
    ($($key:literal => $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut props = $crate::analytics::Props::new();
        $(props.insert($key.into(), ::serde_json::json!($value));)*
        props
    }};
}
pub(crate) use props;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_go_by_question_id() {
        let feedback = answers(&Response {
            rating: Some(0),
            improve: "Faster scans".into(),
            ..Default::default()
        });
        assert_eq!(feedback[&response_key(RATING_QUESTION)], json!(0));
        assert_eq!(
            feedback[&response_key(IMPROVE_QUESTION)],
            json!("Faster scans")
        );
        assert!(!feedback.contains_key(&response_key(PROBLEM_QUESTION)));
        assert_eq!(feedback["$survey_questions"].as_array().unwrap().len(), 3);

        let problem = answers(&Response {
            problem: "It froze".into(),
            ..Default::default()
        });
        assert_eq!(problem[&response_key(PROBLEM_QUESTION)], json!("It froze"));
        assert!(!problem.contains_key(&response_key(RATING_QUESTION)));
    }

    #[test]
    fn scrubs_the_home_folder() {
        let message = "could not read /Users/sam/Projects/secret/file.txt";
        assert_eq!(
            scrub(message, "/Users/sam"),
            "could not read ~/Projects/secret/file.txt"
        );
    }

    #[test]
    fn source_files_drop_the_build_machine() {
        assert_eq!(source_file("src/card.rs"), "src/card.rs");
        assert_eq!(
            source_file(
                "/Users/sam/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.9/src/app.rs"
            ),
            "gpui-pre-0.3.9/src/app.rs"
        );
    }

    #[test]
    fn ids_are_version_4_uuids() {
        let id = uuid_v4([0xff; 16]);
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
    }
}
