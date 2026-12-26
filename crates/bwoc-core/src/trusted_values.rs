//! What a trusted directory said when it was first used.
//!
//! Trusting a directory (see [`crate::workdir_trust`]) lets a few values in its
//! files take effect outside the sandbox: programs to run and addresses that
//! receive the provider key. It also lets its permission policy allow tools.
//! Those files can change after the operator trusted them, so the values are
//! recorded outside the directory and a changed one is not used until the
//! operator accepts it with `bwoc workspace trust`. A changed policy can still
//! tighten permissions.
//!
//! The harness records a directory when a session starts, before anything runs
//! in it. Everything else only compares. The record is one JSON line per
//! directory in `trusted-values.jsonl`, next to the trust list.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::workdir_trust;

/// The manifest's Tier 2 memory command.
pub const DEEP_MEMORY_CMD: &str = "deepMemoryCmd";
/// The files in the directory that `deepMemoryCmd` runs, with their hashes.
pub const DEEP_MEMORY_FILES: &str = "deepMemoryCmd files";
/// The manifest's provider address.
pub const BASE_URL: &str = "baseUrl";
/// The vendor CLI of a manifest with `"backend": "cli"`.
pub const CLI_CMD: &str = "cliCmd";
/// The file in the directory that `cliCmd` is, with its hash.
pub const CLI_FILES: &str = "cliCmd files";
/// `[runtime] endpoint` in the project's `.bwoc/config.toml`.
pub const ENDPOINT: &str = "endpoint";

/// Prefix of the entries read from `.bwoc/harness-policy.toml`, one per
/// setting: `default_mode`, `tools.<name>`, `patterns`. Comments, layout and
/// `schema_version` are not settings, so changing them changes nothing here.
pub const POLICY: &str = "harness-policy.toml ";

/// The vendor CLI used when a manifest names none.
pub const DEFAULT_CLI_CMD: &str = "claude";
/// Vendor CLIs an untrusted manifest may name: found on `PATH`, never in the
/// directory.
const KNOWN_CLIS: [&str; 2] = [DEFAULT_CLI_CMD, "codex"];

/// Name → value. A value that is not set has no entry.
pub type Values = BTreeMap<String, String>;

/// SHA-256 as hex. The caller brings it: this crate carries no crypto.
pub type Hash = fn(&[u8]) -> String;

#[derive(serde::Serialize, serde::Deserialize)]
struct Entry {
    dir: PathBuf,
    /// Written by `bwoc workspace trust`, not by a session's first use.
    #[serde(default)]
    accepted: bool,
    /// [`COMPLETE`] when `values` covers everything [`current`] reads. BWOC
    /// 4.3.1 wrote 0 and did not record the policy.
    #[serde(default)]
    version: u8,
    values: Values,
}

/// The version of an entry that covers everything [`current`] reads.
const COMPLETE: u8 = 1;

impl Entry {
    fn new(dir: &Path, accepted: bool, values: Values) -> Self {
        Entry {
            dir: canonical(dir),
            accepted,
            version: COMPLETE,
            values,
        }
    }
}

/// The record file. `None` when no home can be resolved.
pub fn store_path() -> Option<PathBuf> {
    workdir_trust::list_path().map(|p| p.with_file_name("trusted-values.jsonl"))
}

/// The values the files in `dir` hold now.
pub fn current(dir: &Path, hash: Hash) -> Values {
    let manifest: serde_json::Value = std::fs::read(dir.join("config.manifest.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let field = |key: &str| manifest[key].as_str().and_then(configured);

    let mut values = Values::new();
    if let Some(cmd) = field(DEEP_MEMORY_CMD) {
        add_command(
            &mut values,
            DEEP_MEMORY_CMD,
            DEEP_MEMORY_FILES,
            cmd,
            dir,
            hash,
        );
    }
    if let Some(cmd) = vendor_cli(manifest["backend"].as_str(), manifest[CLI_CMD].as_str()) {
        add_command(&mut values, CLI_CMD, CLI_FILES, cmd, dir, hash);
    }
    if let Some(url) = field(BASE_URL) {
        values.insert(BASE_URL.into(), url.into());
    }
    if let Some(url) = project_endpoint(dir) {
        values.insert(ENDPOINT.into(), url);
    }
    values.extend(policy_settings(dir));
    values
}

/// The settings of the directory's permission policy, empty without a file.
/// A file that cannot be read is what the harness makes of it: deny everything.
fn policy_settings(dir: &Path) -> Values {
    let path = dir.join(".bwoc").join("harness-policy.toml");
    if !path.exists() {
        return Values::new();
    }
    let file: toml::Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str(&text).ok())
        .unwrap_or_else(|| toml::Value::Table(toml::Table::new()));
    let text = |v: &toml::Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    let default_mode = file.get("default_mode").map_or("deny".into(), text);

    let mut out = Values::from([(format!("{POLICY}default_mode"), default_mode)]);
    let tools = file.get("tools").and_then(toml::Value::as_table);
    for (tool, mode) in tools.into_iter().flatten() {
        out.insert(format!("{POLICY}tools.{tool}"), text(mode));
    }
    if let Some(patterns) = file.get("patterns") {
        let json = serde_json::to_string(patterns).unwrap_or_else(|_| patterns.to_string());
        out.insert(format!("{POLICY}patterns"), json);
    }
    out
}

fn only_policy(values: &Values) -> Values {
    let policy = values.iter().filter(|(name, _)| name.starts_with(POLICY));
    policy.map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// A policy file that is not the recorded one.
pub struct PolicyChange {
    /// The recorded settings, empty when there was no file.
    pub recorded: Values,
    /// One line per setting that differs, for the operator.
    pub lines: Vec<String>,
}

/// Did the permission policy in `dir` change since it was recorded? `None` also
/// when there is no record of it, or when `BWOC_TRUST_WORKDIR=1` vouches for
/// this process.
pub fn changed_policy(dir: &Path) -> Result<Option<PolicyChange>, String> {
    if workdir_trust::is_trusted_by_env() {
        return Ok(None);
    }
    store_path().map_or(Ok(None), |store| changed_policy_in(&store, dir))
}

fn changed_policy_in(store: &Path, dir: &Path) -> Result<Option<PolicyChange>, String> {
    let Some(entry) = recorded(store, dir)?.filter(|e| e.version >= COMPLETE) else {
        return Ok(None);
    };
    let (recorded, now) = (only_policy(&entry.values), policy_settings(dir));
    let lines = differences(&recorded, &now);
    Ok((!lines.is_empty()).then_some(PolicyChange { recorded, lines }))
}

/// One line per value that differs. `{:?}` escapes control characters: the
/// values come from the directory and the lines go to a terminal.
pub fn differences(was: &Values, now: &Values) -> Vec<String> {
    let names: std::collections::BTreeSet<&String> = was.keys().chain(now.keys()).collect();
    names
        .into_iter()
        .filter(|name| was.get(*name) != now.get(*name))
        .map(|name| {
            let name_shown = name.escape_debug();
            let (was, now) = (show(was.get(name)), show(now.get(name)));
            format!("{name_shown}: {was} -> {now}")
        })
        .collect()
}

fn show(value: Option<&String>) -> String {
    value.map_or_else(|| "not set".to_string(), |v| format!("{v:?}"))
}

fn add_command(out: &mut Values, key: &str, files_key: &str, cmd: &str, dir: &Path, hash: Hash) {
    out.insert(key.into(), cmd.into());
    let files = command_files(cmd, dir, hash);
    if !files.is_empty() {
        out.insert(files_key.into(), files);
    }
}

/// A value that is really set: not blank and not the template's placeholder.
fn configured(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value != crate::deep_memory::UNCONFIGURED_PLACEHOLDER).then_some(value)
}

/// The vendor CLI a manifest makes the harness run, if any.
fn vendor_cli<'a>(backend: Option<&str>, cli_cmd: Option<&'a str>) -> Option<&'a str> {
    (backend.map(str::trim) == Some("cli"))
        .then(|| cli_cmd.and_then(configured).unwrap_or(DEFAULT_CLI_CMD))
}

/// The files in `dir` that `cmd` names, as `path=hash`. Naming a file in the
/// directory is not enough to know what will run: its content can change too.
/// The value of a `--long` option is left out, because that is where a data
/// file goes (`--db memories/store.sqlite`).
fn command_files(cmd: &str, dir: &Path, hash: Hash) -> String {
    let root = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut files = Vec::new();
    let mut previous = "";
    for word in cmd.split_whitespace() {
        let option_value = previous.starts_with("--");
        previous = word;
        if option_value || word.starts_with('-') {
            continue;
        }
        let named = root.join(word);
        let Ok(target) = named.canonicalize() else {
            continue;
        };
        let inside = target.starts_with(&root)
            || (named.starts_with(&root) && !Path::new(word).components().any(is_parent));
        if inside && target.is_file() {
            let content = std::fs::read(&target).map_or_else(|_| "unreadable".into(), |b| hash(&b));
            files.push(format!("{}={content}", target.display()));
        }
    }
    files.join(" ")
}

fn is_parent(part: Component<'_>) -> bool {
    part == Component::ParentDir
}

/// The nearest ancestor of `start` (inclusive) holding a `.git` entry.
fn find_git_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(".git").exists())
        .map(Path::to_path_buf)
}

/// `.bwoc/config.toml` in `cwd` or an ancestor up to the git root. Outside a
/// git repository only `cwd` itself is checked, so a stray file higher up the
/// tree never configures an unrelated directory.
pub fn find_project_config(cwd: &Path) -> Option<PathBuf> {
    let stop = find_git_root(cwd);
    for dir in cwd.ancestors() {
        let candidate = dir.join(".bwoc").join("config.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        match &stop {
            Some(root) if dir == root => break,
            None => break,
            _ => {}
        }
    }
    None
}

fn project_endpoint(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(find_project_config(dir)?).ok()?;
    let config: toml::Value = toml::from_str(&text).ok()?;
    let url = config.get("runtime")?.get("endpoint")?.as_str()?;
    configured(url).map(str::to_string)
}

/// Record `dir` if the operator listed it (or the workspace it is an agent of)
/// and it has no record yet. A record from before the policy was covered keeps
/// its values and gains the policy. Call it when a session starts, before anything
/// can run in the directory.
pub fn record(dir: &Path, hash: Hash) -> Result<(), String> {
    let (Some(list), Some(store)) = (workdir_trust::list_path(), store_path()) else {
        return Ok(());
    };
    record_in(&store, &list, dir, hash)
}

fn record_in(store: &Path, list: &Path, dir: &Path, hash: Hash) -> Result<(), String> {
    if !workdir_trust::is_covered(list, dir) {
        return Ok(());
    }
    match recorded(store, dir)? {
        None => append(store, &Entry::new(dir, false, current(dir, hash))),
        Some(mut entry) if entry.version < COMPLETE => {
            entry.values.extend(policy_settings(dir));
            entry.version = COMPLETE;
            append(store, &entry)
        }
        Some(_) => Ok(()),
    }
}

/// The operator accepts what `dir` says now: list it as trusted unless its
/// workspace already is, and replace its record. Returns the record it
/// replaces, if any, and the new one.
pub fn accept(dir: &Path, hash: Hash) -> Result<(Option<Values>, Values), String> {
    let (Some(list), Some(store)) = (workdir_trust::list_path(), store_path()) else {
        return Err("no home directory: set HOME or BWOC_HOME".into());
    };
    accept_in(&store, &list, dir, hash)
}

fn accept_in(
    store: &Path,
    list: &Path,
    dir: &Path,
    hash: Hash,
) -> Result<(Option<Values>, Values), String> {
    let before = recorded(store, dir)?.map(|e| e.values);
    let now = current(dir, hash);
    append(store, &Entry::new(dir, true, now.clone()))?;
    if !workdir_trust::is_covered(list, dir) {
        workdir_trust::add_to_list(list, dir)?;
    }
    Ok((before, now))
}

/// The operator just set `name` themselves, so the record follows: `None` for
/// "not set". Nothing else in the record changes. Returns the value it replaces.
pub fn accept_value(dir: &Path, name: &str, value: Option<&str>) -> Result<Option<String>, String> {
    store_path().map_or(Ok(None), |store| accept_value_in(&store, dir, name, value))
}

fn accept_value_in(
    store: &Path,
    dir: &Path,
    name: &str,
    value: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(mut entry) = recorded(store, dir)? else {
        return Ok(None); // The next session records what it finds.
    };
    let was = entry.values.remove(name);
    if let Some(value) = value {
        entry.values.insert(name.into(), value.into());
    }
    if entry.values.get(name) != was.as_ref() {
        entry.accepted = true;
        append(store, &entry)?;
    }
    Ok(was)
}

/// Is `now` the value of `name` that was recorded for `dir`? Also yes when
/// there is no record, or when `BWOC_TRUST_WORKDIR=1` vouches for this process.
/// The error says what changed and how to accept it.
pub fn check(dir: &Path, name: &str, now: Option<&str>) -> Result<(), String> {
    if workdir_trust::is_trusted_by_env() {
        return Ok(());
    }
    store_path().map_or(Ok(()), |store| check_in(&store, dir, name, now))
}

fn check_in(store: &Path, dir: &Path, name: &str, now: Option<&str>) -> Result<(), String> {
    let Some(entry) = recorded(store, dir)? else {
        return Ok(());
    };
    let (was, now) = (entry.values.get(name), now.map(str::to_string));
    if was == now.as_ref() {
        return Ok(());
    }
    let now = now.as_ref();
    let dir = canonical(dir);
    Err(format!(
        "`{name}` in {} is not used, because it changed since this directory was trusted \
         (was {}, now {}). If you made the change, run `bwoc workspace trust {}`",
        dir.display(),
        show(was),
        show(now),
        dir.display()
    ))
}

/// Compare a command and the files it runs with the record.
pub fn check_command(dir: &Path, name: &str, files_name: &str, hash: Hash) -> Result<(), String> {
    let now = current(dir, hash);
    let get = |key: &str| now.get(key).map(String::as_str);
    check(dir, name, get(name))?;
    check(dir, files_name, get(files_name))
}

/// May the harness run the vendor CLI the manifest in `agent_dir` names? A
/// known CLI is found on `PATH`; anything else is a program the directory
/// chose, so the operator must trust the directory first.
pub fn check_vendor_cli(
    agent_dir: &Path,
    backend: Option<&str>,
    cli_cmd: Option<&str>,
    hash: Hash,
) -> Result<(), String> {
    let Some(cmd) = vendor_cli(backend, cli_cmd) else {
        return Ok(());
    };
    if !KNOWN_CLIS.contains(&cmd) && !workdir_trust::is_trusted_agent(agent_dir) {
        return Err(format!(
            "`cliCmd` in {} names the program {cmd:?}, and this directory is not trusted. If you \
             trust it, run `bwoc workspace trust {}`",
            agent_dir.join("config.manifest.json").display(),
            canonical(agent_dir).display()
        ));
    }
    check_command(agent_dir, CLI_CMD, CLI_FILES, hash)
}

fn canonical(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// The record in force for `dir`: the operator's latest, else the first use, a
/// completed one before the one it completes. A line that cannot be read is an
/// error, so damage never reads as "no record".
fn recorded(store: &Path, dir: &Path) -> Result<Option<Entry>, String> {
    let text = match std::fs::read_to_string(store) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("cannot read {}: {e}", store.display())),
    };
    let dir = canonical(dir);
    let mut found: Option<Entry> = None;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let entry: Entry = serde_json::from_str(line)
            .map_err(|e| format!("cannot read line {} of {}: {e}", n + 1, store.display()))?;
        let newer = found.as_ref().is_none_or(|f| entry.version > f.version);
        if entry.dir == dir && (entry.accepted || newer) {
            found = Some(entry);
        }
    }
    Ok(found)
}

fn append(store: &Path, entry: &Entry) -> Result<(), String> {
    let line = serde_json::to_string(entry).map_err(|e| e.to_string())? + "\n";
    let write = || {
        if let Some(parent) = store.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut options = std::fs::OpenOptions::new();
        options.append(true).create(true);
        // A provider address can carry a password.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        // One write call, so two sessions starting together cannot mix lines.
        options.open(store)?.write_all(line.as_bytes())
    };
    write().map_err(|e: std::io::Error| format!("cannot write {}: {e}", store.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(bytes: &[u8]) -> String {
        format!("{}:{}", bytes.len(), String::from_utf8_lossy(bytes))
    }

    struct Home {
        root: tempfile::TempDir,
        store: PathBuf,
        list: PathBuf,
        dir: PathBuf,
    }

    /// `<root>/ws/agents/a`, with `<root>/ws` listed when `listed`.
    fn home(listed: bool) -> Home {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ws/agents/a");
        std::fs::create_dir_all(&dir).unwrap();
        let list = root.path().join("trusted-dirs");
        if listed {
            let ws = root.path().join("ws");
            std::fs::write(&list, format!("{}\n", ws.display())).unwrap();
        }
        let store = root.path().join("home/trusted-values.jsonl");
        Home {
            root,
            store,
            list,
            dir,
        }
    }

    impl Home {
        fn manifest(&self, json: &str) {
            std::fs::write(self.dir.join("config.manifest.json"), json).unwrap();
        }
        fn record(&self) {
            record_in(&self.store, &self.list, &self.dir, hash).unwrap();
        }
        fn changed(&self, name: &str) -> bool {
            let now = current(&self.dir, hash);
            check_in(
                &self.store,
                &self.dir,
                name,
                now.get(name).map(String::as_str),
            )
            .is_err()
        }
    }

    #[test]
    fn a_value_changed_after_the_first_session_is_refused_until_accepted() {
        let h = home(true);
        h.manifest(r#"{"deepMemoryCmd":"mem","baseUrl":"https://a.example/v1"}"#);
        h.record();
        assert!(!h.changed(DEEP_MEMORY_CMD) && !h.changed(BASE_URL));

        h.manifest(r#"{"deepMemoryCmd":"sh -c x","baseUrl":"https://b.example/v1"}"#);
        h.record(); // A later session start must not adopt the change.
        assert!(h.changed(DEEP_MEMORY_CMD) && h.changed(BASE_URL));

        let (before, now) = accept_in(&h.store, &h.list, &h.dir, hash).unwrap();
        assert_eq!(before.unwrap()[DEEP_MEMORY_CMD], "mem");
        assert_eq!(now[DEEP_MEMORY_CMD], "sh -c x");
        assert!(!h.changed(DEEP_MEMORY_CMD) && !h.changed(BASE_URL));
    }

    #[test]
    fn a_value_added_later_counts_as_changed() {
        let h = home(true);
        h.manifest(r##"{"deepMemoryCmd":"# (Tier 2 not configured)","baseUrl":" "}"##);
        h.record();
        assert!(current(&h.dir, hash).is_empty());
        h.manifest(r#"{"backend":"cli","deepMemoryCmd":"x"}"#);
        std::fs::create_dir_all(h.dir.join(".bwoc")).unwrap();
        let config = "[runtime]\nendpoint = \"https://b.example/v1\"\n";
        std::fs::write(h.dir.join(".bwoc/config.toml"), config).unwrap();
        for name in [DEEP_MEMORY_CMD, CLI_CMD, ENDPOINT] {
            assert!(h.changed(name), "{name}");
        }
        assert!(!h.changed(BASE_URL));
    }

    #[test]
    fn the_content_of_a_program_in_the_directory_is_part_of_the_record() {
        let h = home(true);
        std::fs::write(h.dir.join("mem.sh"), "one").unwrap();
        std::fs::write(h.dir.join("store.db"), "1").unwrap();
        h.manifest(r#"{"deepMemoryCmd":"sh ./mem.sh --db store.db"}"#);
        h.record();
        std::fs::write(h.dir.join("store.db"), "2").unwrap();
        assert!(!h.changed(DEEP_MEMORY_FILES), "a data file may change");
        std::fs::write(h.dir.join("mem.sh"), "two").unwrap();
        assert!(!h.changed(DEEP_MEMORY_CMD) && h.changed(DEEP_MEMORY_FILES));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_directory_is_followed() {
        let h = home(true);
        let outside = h.root.path().join("tool");
        std::fs::write(&outside, "tool").unwrap();
        std::os::unix::fs::symlink(&outside, h.dir.join("mem")).unwrap();
        h.manifest(r#"{"deepMemoryCmd":"./mem"}"#);
        h.record();
        assert!(!h.changed(DEEP_MEMORY_FILES));
        std::fs::remove_file(h.dir.join("mem")).unwrap();
        std::os::unix::fs::symlink("/bin/sh", h.dir.join("mem")).unwrap();
        assert!(h.changed(DEEP_MEMORY_FILES));
    }

    #[test]
    fn an_unlisted_directory_is_not_recorded_until_accepted() {
        let h = home(false);
        h.manifest(r#"{"baseUrl":"https://a.example/v1"}"#);
        h.record();
        assert!(!h.store.exists());
        accept_in(&h.store, &h.list, &h.dir, hash).unwrap();
        assert!(workdir_trust::is_listed(&h.list, &h.dir));
        h.manifest(r#"{"baseUrl":"https://b.example/v1"}"#);
        assert!(h.changed(BASE_URL));
    }

    #[test]
    fn accepting_an_agent_of_a_trusted_workspace_does_not_list_the_agent() {
        let h = home(true);
        accept_in(&h.store, &h.list, &h.dir, hash).unwrap();
        assert!(!workdir_trust::is_listed(&h.list, &h.dir));
    }

    impl Home {
        fn policy(&self, text: &str) {
            std::fs::create_dir_all(self.dir.join(".bwoc")).unwrap();
            std::fs::write(self.dir.join(".bwoc/harness-policy.toml"), text).unwrap();
        }
        fn policy_changes(&self) -> Vec<String> {
            let change = changed_policy_in(&self.store, &self.dir).unwrap();
            change.map(|c| c.lines).unwrap_or_default()
        }
    }

    #[test]
    fn a_changed_policy_setting_is_named_and_a_comment_is_not_a_change() {
        let h = home(true);
        h.policy("schema_version = 2\n[tools]\ngit = \"ask\"\n");
        h.record();
        h.policy("# mine\nschema_version = 3\ndefault_mode = \"deny\"\ntools.git = \"ask\"\n");
        assert_eq!(h.policy_changes(), Vec::<String>::new());

        let wide = "[tools]\ngit = \"allow\"\n[[patterns]]\npattern = \"x\"\nmode = \"allow\"\n";
        h.policy(wide);
        let changes = h.policy_changes();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(
            changes[1].ends_with(r#"tools.git: "ask" -> "allow""#),
            "{changes:?}"
        );
        accept_in(&h.store, &h.list, &h.dir, hash).unwrap();
        assert!(h.policy_changes().is_empty());
    }

    #[test]
    fn a_value_the_operator_set_is_accepted_alone() {
        let h = home(true);
        h.manifest(r#"{"baseUrl":"https://a.example/v1"}"#);
        h.record();
        h.manifest(r#"{"baseUrl":"https://b.example/v1"}"#);
        let set = |value| accept_value_in(&h.store, &h.dir, ENDPOINT, value).unwrap();
        assert_eq!(set(Some("https://c.example/v1")), None);
        let check = |value| check_in(&h.store, &h.dir, ENDPOINT, Some(value));
        assert!(check("https://c.example/v1").is_ok());
        assert!(h.changed(BASE_URL), "the rest is still compared");
        assert_eq!(set(None).as_deref(), Some("https://c.example/v1"));
        assert!(check("https://c.example/v1").is_err());
    }

    #[test]
    fn a_policy_added_or_removed_later_is_a_change() {
        let h = home(true);
        h.record();
        h.policy("");
        assert_eq!(h.policy_changes().len(), 1);
        accept_in(&h.store, &h.list, &h.dir, hash).unwrap();
        std::fs::remove_file(h.dir.join(".bwoc/harness-policy.toml")).unwrap();
        assert_eq!(h.policy_changes().len(), 1);
    }

    /// A 4.3.1 record knows no policy. It must not read as "there was none",
    /// and completing it must not adopt a changed address.
    #[test]
    fn an_older_record_gains_the_policy_and_keeps_its_values() {
        for accepted in [false, true] {
            let h = home(true);
            std::fs::create_dir_all(h.store.parent().unwrap()).unwrap();
            let old = serde_json::json!({
                "dir": canonical(&h.dir), "accepted": accepted,
                "values": { "baseUrl": "https://a.example/v1" },
            });
            std::fs::write(&h.store, format!("{old}\n")).unwrap();
            h.manifest(r#"{"baseUrl":"https://b.example/v1"}"#);
            h.policy("default_mode = \"ask\"\n");
            assert!(h.policy_changes().is_empty(), "not recorded yet");
            h.record();
            assert!(h.changed(BASE_URL));
            assert!(h.policy_changes().is_empty());
            h.policy("default_mode = \"allow\"\n");
            h.record();
            assert_eq!(h.policy_changes().len(), 1);
        }
    }

    #[test]
    fn a_damaged_record_is_an_error_not_an_absent_one() {
        let h = home(true);
        h.record();
        std::fs::write(&h.store, "{not json\n").unwrap();
        assert!(h.changed(BASE_URL));
        assert!(record_in(&h.store, &h.list, &h.dir, hash).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn the_record_is_private_to_the_operator() {
        use std::os::unix::fs::PermissionsExt;
        let h = home(true);
        h.record();
        let mode = std::fs::metadata(&h.store).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn an_untrusted_manifest_may_name_only_a_known_vendor_cli() {
        let h = home(false);
        let ask = |backend, cmd| check_vendor_cli(&h.dir, backend, cmd, hash);
        assert!(ask(Some("cli"), None).is_ok());
        assert!(ask(Some("cli"), Some("codex")).is_ok());
        assert!(ask(Some("ollama"), Some("./x")).is_ok(), "not used");
        assert!(ask(Some("cli"), Some("./x")).is_err());
        assert!(ask(Some("cli"), Some("bash")).is_err());
    }
}
