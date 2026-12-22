//! Checks the project website for a newer Sprixel release. It fetches `versions.json`, picks the
//! highest version it lists and compares it with the running build. This is the only module that
//! talks to the network. The fetch runs on a background thread, so the window never waits for it,
//! and a failure only ever becomes a message: it never stops the editor.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

/// The list of releases, published next to the website's other pages.
pub const VERSIONS_URL: &str = "https://sprixel.org/versions.json";

/// How long a check may take before it counts as failed.
const TIMEOUT: Duration = Duration::from_secs(10);

/// One entry of the release list.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    /// The page to download from. Only `https://` links are kept.
    pub url: String,
    /// Whether the list marks this release as the current one (`"latest": true`).
    pub latest: bool,
}

/// What a check found.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    UpToDate,
    Newer(Release),
    Failed(String),
}

/// Reads a version such as `0.4.3` into its three numbers. Anything else, such as `0.4` or
/// `0.5.0-beta`, is not a release this build can compare, so it gives `None`.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().split('.');
    let mut out = [0u64; 3];
    for slot in out.iter_mut() {
        *slot = parts.next()?.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    Some(out)
}

/// Reads `versions.json`: an object with a `releases` array of `{ "version", "date", "url" }`.
/// Entries that are missing a field, have a version this build can't read, or link anywhere other
/// than `https://` are skipped, so one bad entry doesn't hide the rest.
pub fn parse_list(text: &str) -> Result<Vec<Release>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("the release list is not valid JSON ({e})"))?;
    let entries = value
        .get("releases")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "the release list has no releases".to_string())?;
    Ok(entries.iter().filter_map(release_from).collect())
}

fn release_from(entry: &serde_json::Value) -> Option<Release> {
    let version = entry.get("version")?.as_str()?.to_string();
    parse_version(&version)?;
    let url = entry.get("url")?.as_str()?.to_string();
    if !url.starts_with("https://") {
        return None;
    }
    let date = entry.get("date").and_then(|d| d.as_str()).unwrap_or("").to_string();
    let latest = entry.get("latest").and_then(|l| l.as_bool()).unwrap_or(false);
    Some(Release { version, date, url, latest })
}

/// Compares the running version with the list and says whether a newer release is there.
pub fn judge(current: &str, releases: &[Release]) -> Outcome {
    let Some(now) = parse_version(current) else {
        return Outcome::Failed(format!("this build has an unknown version ({current})"));
    };
    // The entry marked latest is the current release. Without one, the highest version listed is.
    let flagged = releases.iter().find(|r| r.latest).and_then(|r| parse_version(&r.version).map(|v| (v, r)));
    let newest = flagged
        .or_else(|| releases.iter().filter_map(|r| parse_version(&r.version).map(|v| (v, r))).max_by_key(|(v, _)| *v));
    match newest {
        None => Outcome::Failed("the release list has no usable releases".to_string()),
        Some((v, release)) if v > now => Outcome::Newer(release.clone()),
        Some(_) => Outcome::UpToDate,
    }
}

/// The sentence the editor shows for an outcome.
pub fn describe(outcome: &Outcome) -> String {
    match outcome {
        Outcome::UpToDate => "You have the latest version of Sprixel.".to_string(),
        Outcome::Newer(r) if r.date.is_empty() => format!("Sprixel {} is available.", r.version),
        Outcome::Newer(r) => format!("Sprixel {} is available, released {}.", r.version, r.date),
        Outcome::Failed(e) => format!("Could not check for updates: {e}."),
    }
}

/// Downloads the release list. The request names only the program, with no details about the
/// person or the machine.
fn fetch(url: &str) -> Result<String, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent.get(url).header("User-Agent", "Sprixel").call().map_err(|e| e.to_string())?;
    response.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// Runs a full check against the website. Blocking, so call it from a background thread.
pub fn check(current: &str) -> Outcome {
    match fetch(VERSIONS_URL).and_then(|text| parse_list(&text)) {
        Ok(releases) => judge(current, &releases),
        Err(e) => Outcome::Failed(e),
    }
}

/// Keeps one check running at a time and hands back its result when it finishes.
#[derive(Default)]
pub struct Checker {
    running: Option<Receiver<Outcome>>,
    /// Whether the running check was started by the About button, rather than on launch.
    manual: bool,
    /// The result of the most recent check, shown in About.
    pub last: Option<Outcome>,
}

impl Checker {
    pub fn is_checking(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a check in the background, unless one is already running.
    pub fn start(&mut self, current: &str, manual: bool) {
        if self.running.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let current = current.to_string();
        std::thread::spawn(move || {
            // The receiver is gone only if the editor closed first; nothing is lost then.
            let _ = tx.send(check(&current));
        });
        self.running = Some(rx);
        self.manual = manual;
    }

    /// Returns the result of a finished check, with whether it was started by the About button.
    pub fn poll(&mut self) -> Option<(Outcome, bool)> {
        let received = match self.running.as_ref()?.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome::Failed("the check stopped unexpectedly".to_string()),
        };
        self.running = None;
        self.last = Some(received.clone());
        Some((received, self.manual))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{
        "releases": [
            { "version": "0.4.3", "date": "2026-12-22", "url": "https://github.com/Sprixel-Org/Sprixel/releases/tag/v0.4.3" },
            { "version": "0.5.0", "date": "2027-03-01", "url": "https://sprixel.org/downloads/" },
            { "version": "0.4.10", "date": "2027-01-15", "url": "https://sprixel.org/downloads/" }
        ]
    }"#;

    #[test]
    fn a_version_is_read_as_three_numbers() {
        assert_eq!(parse_version("0.4.3"), Some([0, 4, 3]));
        assert_eq!(parse_version(" 1.10.0 "), Some([1, 10, 0]));
        assert_eq!(parse_version("0.4"), None, "two numbers are not a release");
        assert_eq!(parse_version("0.4.3.1"), None);
        assert_eq!(parse_version("0.5.0-beta"), None, "pre-release tags are not compared");
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn the_list_keeps_valid_https_entries_and_skips_the_rest() {
        let text = r#"{ "releases": [
            { "version": "0.4.3", "date": "2026-12-22", "url": "https://sprixel.org/downloads/" },
            { "version": "0.4", "url": "https://sprixel.org/downloads/" },
            { "version": "0.4.5", "url": "http://example.org/insecure" },
            { "version": "0.4.6" },
            { "date": "2027-01-01", "url": "https://sprixel.org/downloads/" }
        ] }"#;
        let releases = parse_list(text).unwrap();
        assert_eq!(releases.len(), 1, "only the first entry is complete and secure");
        assert_eq!(releases[0].version, "0.4.3");
    }

    #[test]
    fn a_list_without_releases_or_with_broken_json_is_an_error() {
        assert!(parse_list("not json").unwrap_err().contains("not valid JSON"));
        assert!(parse_list(r#"{ "latest": "0.4.3" }"#).unwrap_err().contains("no releases"));
    }

    #[test]
    fn the_highest_listed_version_is_compared_not_the_first() {
        let releases = parse_list(LIST).unwrap();
        match judge("0.4.3", &releases) {
            Outcome::Newer(r) => assert_eq!(r.version, "0.5.0", "0.5.0 beats 0.4.10 and 0.4.3"),
            other => panic!("expected a newer release, got {other:?}"),
        }
    }

    #[test]
    fn the_entry_marked_latest_is_the_current_release() {
        let text = r#"{ "releases": [
            { "version": "0.5.0", "url": "https://sprixel.org/downloads/" },
            { "version": "0.4.10", "url": "https://sprixel.org/downloads/", "latest": true }
        ] }"#;
        let releases = parse_list(text).unwrap();
        assert!(releases[1].latest && !releases[0].latest);
        match judge("0.4.3", &releases) {
            Outcome::Newer(r) => assert_eq!(r.version, "0.4.10", "the flagged release wins over a higher number"),
            other => panic!("expected a newer release, got {other:?}"),
        }
    }

    #[test]
    fn the_running_version_is_up_to_date_when_nothing_newer_is_listed() {
        let releases = parse_list(LIST).unwrap();
        assert_eq!(judge("0.5.0", &releases), Outcome::UpToDate);
        assert_eq!(judge("0.6.0", &releases), Outcome::UpToDate, "a build ahead of the list is not told to downgrade");
    }

    #[test]
    fn an_empty_list_or_an_unknown_build_version_is_a_failure() {
        assert!(matches!(judge("0.4.4", &[]), Outcome::Failed(_)));
        assert!(matches!(judge("dev", &parse_list(LIST).unwrap()), Outcome::Failed(_)));
    }

    #[test]
    fn the_messages_say_what_was_found() {
        let newer = Release {
            version: "0.5.0".into(),
            date: "2027-03-01".into(),
            url: "https://sprixel.org/".into(),
            latest: false,
        };
        assert_eq!(describe(&Outcome::Newer(newer)), "Sprixel 0.5.0 is available, released 2027-03-01.");
        assert_eq!(describe(&Outcome::UpToDate), "You have the latest version of Sprixel.");
        assert_eq!(
            describe(&Outcome::Failed("the connection timed out".into())),
            "Could not check for updates: the connection timed out."
        );
    }

    #[test]
    fn a_checker_runs_one_check_at_a_time_and_reports_its_result() {
        let mut checker = Checker::default();
        assert!(!checker.is_checking());
        assert!(checker.poll().is_none(), "nothing has been started");
        // Feed a finished result directly, so the test never touches the network.
        let (tx, rx) = mpsc::channel();
        checker.running = Some(rx);
        checker.manual = true;
        assert!(checker.is_checking());
        assert!(checker.poll().is_none(), "the result has not arrived yet");
        tx.send(Outcome::UpToDate).unwrap();
        assert_eq!(checker.poll(), Some((Outcome::UpToDate, true)));
        assert!(!checker.is_checking());
        assert_eq!(checker.last, Some(Outcome::UpToDate));
    }
}
