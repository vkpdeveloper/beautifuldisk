//! Your own things that take space: chat media, device backups, old macOS
//! installers and Xcodes, old agent chats and unfinished downloads. Mostly
//! unpicked, since only you know what you still need, and moved to the Trash
//! rather than deleted, so they can be put back.

use std::collections::HashMap;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::apps::{children, idle_for};
use super::{
    Act, DAY, Found, How, OpenApp, Pick, Step, category_of, count, dir_size, run_for, unused_since,
};
use crate::access;
use crate::disk::Category;
use crate::icons::{Logo, Source};

pub(super) const OPEN_APPS: &[OpenApp] = &[
    OpenApp {
        name: "WhatsApp",
        items: &["WhatsApp media"],
        processes: &["WhatsApp.app/"],
    },
    OpenApp {
        name: "Telegram",
        items: &["Telegram media"],
        processes: &["Telegram.app/"],
    },
];

/// Copies of a file can share their space on APFS, so chat media may free
/// less than it seems to take.
const AT_MOST: &str = concat!(
    "Frees up to this much once the ",
    trash!(),
    " is emptied, since copies can share space."
);

pub(super) fn find(home: &Path, roots: &[(PathBuf, Category)]) -> Vec<Found> {
    let mut found = vec![
        agent_history(home, roots),
        unfinished_downloads(home, roots),
    ];
    if cfg!(target_os = "macos") {
        found.push(mac_installers(roots));
        found.push(other_xcodes(roots));
        // Other apps' folders: reading them without Full Disk Access makes
        // macOS ask.
        if access::full_disk(home) {
            found.push(whatsapp(home, roots));
            found.push(telegram(home, roots));
            found.push(backups(home, roots));
        }
    }
    found
}

/// An item whose lines are `steps`.
fn each(
    name: &str,
    detail: String,
    (hue, icon): (f32, Source),
    category: Category,
    steps: Vec<Step>,
) -> Found {
    Found {
        name: name.into(),
        detail,
        hue,
        icon,
        icon_file: None,
        category,
        pick: Pick::Off,
        bytes: steps.iter().map(|s| s.bytes).sum(),
        how: How::Each(steps),
    }
}

/// A line that moves `paths` to the Trash.
fn trashed(what: String, paths: Vec<PathBuf>) -> Step {
    Step {
        what,
        bytes: paths.iter().map(|p| dir_size(p)).sum(),
        paths,
        act: Act::Trash,
        how: concat!("Moved to the ", trash!()).into(),
    }
}

/// Line names must be unique within an item: one shared by several lines
/// gets its folder's name added.
fn unique(mut steps: Vec<Step>) -> Vec<Step> {
    let names: Vec<String> = steps.iter().map(|s| s.what.clone()).collect();
    for step in &mut steps {
        let shared = names.iter().filter(|n| **n == step.what).count() > 1;
        let folder = step.paths.first().and_then(|p| p.file_name());
        if shared && let Some(folder) = folder {
            step.what = format!("{} ({})", step.what, folder.to_string_lossy());
        }
    }
    steps
}

/// Claude Code and Codex transcripts not touched for a week, a line per
/// Claude Code project and one for Codex. Claude Code keeps its memory of
/// each project beside them, and that stays.
fn agent_history(home: &Path, roots: &[(PathBuf, Category)]) -> Found {
    let projects = home.join(".claude/projects");
    let week = 7 * DAY;
    let mut steps: Vec<Step> = children(&projects)
        .into_iter()
        .map(|project| {
            let name = project.file_name().unwrap_or_default().to_string_lossy();
            let what = format!("Claude Code {name}");
            trashed(what, old_files(&project, week, &project.join("memory")))
        })
        .collect();
    let codex = home.join(".codex/sessions");
    steps.push(trashed("Codex".into(), old_files(&codex, week, &codex)));
    steps.retain(|s| !s.paths.is_empty());
    each(
        "Old agent history",
        "Claude Code and Codex chats untouched for a week. They can't be resumed after.".into(),
        (
            25.0,
            Source::App("com.anthropic.claudefordesktop", Some(Logo::Claude)),
        ),
        category_of(roots, &projects),
        steps,
    )
}

/// Files under `dir` nothing wrote or read for `age`, but none in `keep`.
fn old_files(dir: &Path, age: Duration, keep: &Path) -> Vec<PathBuf> {
    let cutoff = std::time::SystemTime::now() - age;
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match fs::symlink_metadata(&path) {
            Ok(md) if md.is_dir() && path != keep => found.extend(old_files(&path, age, keep)),
            Ok(md) if md.is_file() && unused_since(&md, cutoff) => found.push(path),
            _ => {}
        }
    }
    found
}

/// Downloads a browser left unfinished in Downloads: Chrome's .crdownload,
/// Safari's .download folder and Firefox's .part. One still downloading
/// changed in the last day.
fn unfinished_downloads(home: &Path, roots: &[(PathBuf, Category)]) -> Found {
    let downloads = home.join("Downloads");
    // Reading Downloads the user skipped would make macOS ask.
    let allowed = access::allowed(access::Folder::Downloads);
    let entries = if allowed {
        fs::read_dir(&downloads).ok()
    } else {
        None
    };
    let partial: Vec<(PathBuf, u64)> = entries
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let partial = p
                .extension()
                .is_some_and(|e| matches!(e.to_str(), Some("crdownload" | "download" | "part")));
            partial && idle_for(p, DAY)
        })
        .map(|p| {
            let bytes = dir_size(&p);
            (p, bytes)
        })
        .collect();
    Found {
        name: "Unfinished downloads".into(),
        detail: format!(
            "{} that stopped more than a day ago.",
            count(partial.len(), "download", "downloads")
        ),
        hue: 185.0,
        icon: Source::File,
        icon_file: None,
        category: category_of(roots, &downloads),
        pick: Pick::On,
        bytes: partial.iter().map(|(_, b)| b).sum(),
        how: How::Paths(partial),
    }
}

/// Apps in /Applications whose names match.
fn applications(want: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    fs::read_dir("/Applications")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".app") && want(&name)
        })
        .map(|e| e.path())
        .collect()
}

/// A line that moves an app to the Trash. Finder does it, asking for your
/// password when the app belongs to the system.
fn trashed_app(app: PathBuf) -> Step {
    let what = app.file_stem().map_or_else(
        || app.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    trashed(what, vec![app])
}

fn mac_installers(roots: &[(PathBuf, Category)]) -> Found {
    let steps: Vec<Step> = applications(|name| name.starts_with("Install macOS "))
        .into_iter()
        .map(trashed_app)
        .collect();
    each(
        "Old macOS installers",
        format!(
            "{}. Downloaded again from the App Store.",
            count(steps.len(), "installer", "installers")
        ),
        (0.0, Source::App("com.apple.AppStore", Some(Logo::Apple))),
        category_of(roots, Path::new("/Applications")),
        steps,
    )
}

/// Xcodes besides the one `xcode-select` points into. When it points into
/// none of them, which one you use is unknown and all stay.
fn other_xcodes(roots: &[(PathBuf, Category)]) -> Found {
    // By bundle ID: Xcodes.app, which installs them, is named alike.
    let xcodes: Vec<PathBuf> = applications(|name| name.starts_with("Xcode"))
        .into_iter()
        .filter(|app| {
            plist_value(&app.join("Contents/Info.plist"), "CFBundleIdentifier").as_deref()
                == Some("com.apple.dt.Xcode")
        })
        .collect();
    let active = run_for(
        super::command("/usr/bin/xcode-select").arg("-p"),
        Duration::from_secs(5),
    )
    .and_then(|out| fs::canonicalize(out.trim()).ok());
    let in_use = |app: &Path| match (&active, fs::canonicalize(app)) {
        (Some(active), Ok(app)) => active.starts_with(app),
        _ => false,
    };
    let steps: Vec<Step> = if xcodes.iter().any(|x| in_use(x)) {
        xcodes
            .into_iter()
            .filter(|x| !in_use(x))
            .map(trashed_app)
            .collect()
    } else {
        Vec::new()
    };
    each(
        "Other Xcode versions",
        format!(
            "{}. Keeps the one in use.",
            count(steps.len(), "copy of Xcode", "copies of Xcode")
        ),
        (205.0, super::XCODE),
        category_of(roots, Path::new("/Applications")),
        steps,
    )
}

/// Photos, videos and files of each WhatsApp chat, in Message/Media.
/// Nothing outside it is touched.
fn whatsapp(home: &Path, roots: &[(PathBuf, Category)]) -> Found {
    let shared = home.join("Library/Group Containers/group.net.whatsapp.WhatsApp.shared");
    let media = shared.join("Message/Media");
    let names = chat_names(&shared.join("ChatStorage.sqlite"));
    let steps: Vec<Step> = children(&media)
        .into_iter()
        .filter_map(|chat| {
            let jid = chat.file_name()?.to_string_lossy().into_owned();
            let what = names.get(&jid).cloned().unwrap_or(jid);
            Some(trashed(what, vec![chat]))
        })
        .filter(|s| s.bytes > 0)
        .collect();
    each(
        "WhatsApp media",
        format!(
            "Photos, videos and files from {}. {AT_MOST}",
            count(steps.len(), "chat", "chats")
        ),
        (140.0, Source::App("net.whatsapp.WhatsApp", None)),
        category_of(roots, &media),
        unique(steps),
    )
}

/// The names of WhatsApp chats by the ID their media folder is named
/// after: the chat's own name, or else the name the contact gave
/// themselves. Empty if the database can't be read.
fn chat_names(db: &Path) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(db) = Connection::open_with_flags(read_only_uri(db), flags) else {
        return names;
    };
    for sql in [
        "SELECT ZCONTACTJID, ZPARTNERNAME FROM ZWACHATSESSION",
        "SELECT ZJID, ZPUSHNAME FROM ZWAPROFILEPUSHNAME",
    ] {
        let Ok(mut query) = db.prepare(sql) else {
            continue;
        };
        let Ok(rows) = query.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) else {
            continue;
        };
        for (jid, name) in rows.flatten() {
            // A name on one line, as it shows in a list.
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            if !name.is_empty() {
                names.entry(jid).or_insert(name);
            }
        }
    }
    names
}

/// A URI that opens `path` read-only and immutable, so SQLite takes no
/// locks and leaves the app's journal alone while the app runs.
fn read_only_uri(path: &Path) -> String {
    let mut uri = String::from("file:");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            uri.push(b.into());
        } else {
            let _ = write!(uri, "%{b:02X}");
        }
    }
    uri.push_str("?mode=ro&immutable=1");
    uri
}

/// Media Telegram downloaded, per account, in postbox/media. Telegram
/// downloads it again when you open it. Its databases, in postbox/db and
/// beside the media, are never touched.
fn telegram(home: &Path, roots: &[(PathBuf, Category)]) -> Found {
    let group = home.join("Library/Group Containers/6N38VWS5BX.ru.keepcoder.Telegram");
    let mut steps = Vec::new();
    for variant in ["stable", "appstore", "telegram-data"] {
        for account in children(&group.join(variant)) {
            let Some(name) = account
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
            else {
                continue;
            };
            if !name.starts_with("account-") {
                continue;
            }
            let paths = media_files(&account.join("postbox/media"));
            if !paths.is_empty() {
                steps.push(trashed(format!("{variant}/{name}"), paths));
            }
        }
    }
    each(
        "Telegram media",
        format!(
            "Downloaded media of {}. Downloaded again when you open it. {AT_MOST}",
            count(steps.len(), "account", "accounts")
        ),
        (200.0, Source::App("ru.keepcoder.Telegram", None)),
        category_of(roots, &group),
        steps,
    )
}

/// What is inside Telegram's media folder, but no SQLite database, nor a
/// folder holding one: Telegram keeps its media index there.
fn media_files(media: &Path) -> Vec<PathBuf> {
    let sqlite = |p: &Path| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().contains("sqlite"))
    };
    let holds_sqlite = |dir: &Path| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| sqlite(&e.path()))
    };
    fs::read_dir(media)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| !sqlite(p) && !holds_sqlite(p))
        .collect()
}

/// Backups Finder made of iPhones and iPads, one line each, named by
/// device and date. One moved to another disk and linked back takes no
/// space here, and clearing never follows the link anyway.
fn backups(home: &Path, roots: &[(PathBuf, Category)]) -> Found {
    let dir = home.join("Library/Application Support/MobileSync/Backup");
    let steps: Vec<Step> = if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
        children(&dir)
            .into_iter()
            .map(|backup| trashed(backup_name(&backup), vec![backup]))
            .collect()
    } else {
        Vec::new()
    };
    each(
        "iPhone and iPad backups",
        format!(
            concat!("{}. Gone for good once the ", trash!(), " is emptied."),
            count(steps.len(), "backup", "backups")
        ),
        (265.0, Source::App("com.apple.backup.launcher", None)),
        category_of(roots, &dir),
        unique(steps),
    )
}

/// "Device, 2025-03-14" from the backup's Info.plist, or its folder name.
fn backup_name(backup: &Path) -> String {
    let plist = backup.join("Info.plist");
    let folder = backup
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let device = plist_value(&plist, "Device Name").unwrap_or(folder);
    match plist_value(&plist, "Last Backup Date") {
        // An ISO date: the day is enough.
        Some(date) => format!("{device}, {}", date.get(..10).unwrap_or(&date)),
        None => device,
    }
}

/// A top-level value of a property list, XML or binary, as text.
fn plist_value(plist: &Path, key: &str) -> Option<String> {
    let out = run_for(
        super::command("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(plist),
        Duration::from_secs(5),
    )?;
    let value = out.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    /// Last written and read `by` ago.
    fn age(path: &Path, by: Duration) {
        let then = SystemTime::now() - by;
        fs::File::open(path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(then).set_accessed(then))
            .unwrap();
    }

    #[test]
    fn old_agent_history_keeps_memory() {
        let home = std::env::temp_dir().join(format!("bd-history-{}", std::process::id()));
        let project = home.join(".claude/projects/-Users-me-app");
        fs::create_dir_all(project.join("memory")).unwrap();
        fs::create_dir_all(home.join(".codex/sessions/2026/11/01")).unwrap();
        let month = 30 * DAY;
        for f in [
            ".claude/projects/-Users-me-app/old.jsonl",
            ".claude/projects/-Users-me-app/memory/MEMORY.md",
            ".codex/sessions/2026/11/01/rollout.jsonl",
        ] {
            fs::write(home.join(f), "x".repeat(10_000)).unwrap();
            age(&home.join(f), month);
        }
        fs::write(project.join("new.jsonl"), "x".repeat(10_000)).unwrap();

        let found = agent_history(&home, &[]);
        let How::Each(steps) = &found.how else {
            panic!("not How::Each");
        };
        let lines: Vec<(&str, &[PathBuf])> = steps
            .iter()
            .map(|s| (s.what.as_str(), s.paths.as_slice()))
            .collect();
        // The old transcript and the old session, not the memory or the new chat.
        assert_eq!(
            lines,
            [
                (
                    "Claude Code -Users-me-app",
                    &[project.join("old.jsonl")][..]
                ),
                (
                    "Codex",
                    &[home.join(".codex/sessions/2026/11/01/rollout.jsonl")][..]
                ),
            ]
        );
        assert!(steps.iter().all(|s| matches!(s.act, Act::Trash)));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn finds_only_stalled_downloads() {
        let home = std::env::temp_dir().join(format!("bd-partial-{}", std::process::id()));
        let downloads = home.join("Downloads");
        let safari = downloads.join("big.dmg.download");
        fs::create_dir_all(&safari).unwrap();
        for f in [
            "a.zip.crdownload",
            "b.iso.part",
            "c.pdf",
            "d.mov.crdownload",
        ] {
            fs::write(downloads.join(f), "x").unwrap();
        }
        fs::write(safari.join("big.dmg"), "x").unwrap();
        for f in [
            "a.zip.crdownload",
            "b.iso.part",
            "c.pdf",
            "big.dmg.download/big.dmg",
        ] {
            age(&downloads.join(f), 2 * DAY);
        }
        age(&safari, 2 * DAY);

        let How::Paths(found) = unfinished_downloads(&home, &[]).how else {
            panic!("not How::Paths");
        };
        let mut names: Vec<_> = found
            .iter()
            .filter_map(|(p, _)| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect();
        names.sort();
        fs::remove_dir_all(&home).unwrap();
        // d.mov.crdownload changed just now: maybe still downloading.
        assert_eq!(
            names,
            ["a.zip.crdownload", "b.iso.part", "big.dmg.download"]
        );
    }
}
