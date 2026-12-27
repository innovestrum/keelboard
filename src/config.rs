//! The process's configuration: `KEELBOARD_*` environment variables, parsed here and nowhere else.
//! Unknown `KEELBOARD_*` names are ignored: `KEELBOARD_ROLE` belongs to the agent harness.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::time::Duration;

use thiserror::Error;
use tokio::sync::Semaphore;

use crate::http::LOOPBACK;
use crate::language::Language;
use crate::project::{self, Place, Project};

mod client;
mod connection;

pub(crate) use client::{
    is_attended, is_in_app, is_in_background, plugin_project, plugin_waits, port_of, PROJECT_DIR,
    ROLE_NAME, URL,
};
pub use client::{Address, ClientConfig, ClientConfigError};
pub(crate) use connection::{check_board, check_connection, check_member};
pub use connection::{ConnectionError, Settings};

pub const PORT: &str = "KEELBOARD_PORT";
pub const HOME_BIND: &str = "KEELBOARD_HOME_BIND";
pub const OUTSIDE_PORT: &str = "KEELBOARD_OUTSIDE_PORT";
pub const BIND: &str = "KEELBOARD_BIND";
pub const DATA_DIR: &str = "KEELBOARD_DATA_DIR";
pub const ALLOWED_HOSTS: &str = "KEELBOARD_ALLOWED_HOSTS";
pub const DRAIN_SECS: &str = "KEELBOARD_DRAIN_SECS";
pub const HEADER_TIMEOUT_SECS: &str = "KEELBOARD_HEADER_TIMEOUT_SECS";
pub const MAX_CONNECTIONS: &str = "KEELBOARD_MAX_CONNECTIONS";
pub const WRITE_TIMEOUT_SECS: &str = "KEELBOARD_WRITE_TIMEOUT_SECS";
pub const BODY_TIMEOUT_SECS: &str = "KEELBOARD_BODY_TIMEOUT_SECS";
pub const BLOB_QUOTA_MIB: &str = "KEELBOARD_BLOB_QUOTA_MIB";
pub const MAX_PUSH_MIB: &str = "KEELBOARD_MAX_PUSH_MIB";
pub const PROJECT_NAME: &str = "KEELBOARD_PROJECT_NAME";
pub const BACKUP_DIR: &str = "KEELBOARD_BACKUP_DIR";
pub const AUTO_SEND_SECS: &str = "KEELBOARD_AUTO_SEND_SECS";
pub const REF_LINKS: &str = "KEELBOARD_REF_LINKS";
pub const LANGUAGE: &str = "KEELBOARD_LANGUAGE";
pub const WAKE: &str = "KEELBOARD_WAKE";
pub const PANE: &str = "KEELBOARD_PANE";

const DEFAULT_BIND: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const DEFAULT_PORT: u16 = 8080;
const DEFAULT_DATA_DIR: &str = "./data";
/// Under Docker's 10 s stop timeout, so a drain finishes before the SIGKILL.
const DEFAULT_DRAIN_SECS: u64 = 8;
const DEFAULT_HEADER_TIMEOUT_SECS: u32 = 30;
const DEFAULT_MAX_CONNECTIONS: usize = 256;
const DEFAULT_WRITE_TIMEOUT_SECS: u32 = 30;
const DEFAULT_BODY_TIMEOUT_SECS: u32 = 30;
const DEFAULT_AUTO_SEND_SECS: u32 = 180;
/// Below this an owner who only looks up for a moment would find their answers gone.
const LEAST_AUTO_SEND_SECS: u64 = 10;
pub(crate) const MIB: u64 = 1 << 20;
const DEFAULT_BLOB_QUOTA_MIB: u64 = 1024;
const DEFAULT_MAX_PUSH_MIB: u64 = 64;
/// An export carries each file as one SQLite value, and that holds at most 10^9 bytes (ADR-0006).
pub(crate) const MOST_MAX_PUSH_MIB: u64 = 1_000_000_000 / MIB;
/// Also the store's own default, for a store opened without a config.
pub const DEFAULT_BLOB_QUOTA: u64 = DEFAULT_BLOB_QUOTA_MIB * MIB;

/// The database file inside the data dir.
pub const DB_FILE: &str = "board.db";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// The home door's port (ADR-0019). `0` takes a free one; the startup line names it.
    pub port: u16,
    /// Where the home door listens. It asks for no key, so only our image, whose port the host publishes on
    /// its own loopback, has another address than that.
    pub home_bind: IpAddr,
    /// The outside door's port; without one that door isn't there.
    pub outside_port: Option<u16>,
    /// Where the outside door listens.
    pub bind: IpAddr,
    pub data_dir: PathBuf,
    /// Host names that the outside door accepts besides the loopback ones, lowercased.
    pub allowed_hosts: Vec<String>,
    /// How long a stop waits for in-flight requests before cutting them.
    pub drain: Duration,
    /// How long a connection may take to send a request head, the first one or the next on keep-alive.
    pub header_timeout: Duration,
    /// Connections served at once; past it the board stops accepting until one closes.
    pub max_connections: usize,
    /// How long a response write may make no progress, a client that stopped reading, before the
    /// connection is closed.
    pub write_timeout: Duration,
    /// How long a client may take to send a whole request body.
    pub body_timeout: Duration,
    /// Bytes all blobs may take together.
    pub blob_quota: u64,
    /// Bytes the files of one push may take together, and so the largest file.
    pub max_push: u64,
    /// What the page calls this board; unset or blank is no name.
    pub project_name: Option<String>,
    /// An existing directory for the backups; unset is one inside the data dir.
    pub backup_dir: Option<PathBuf>,
    /// How long the owner has to be away before the page sends their answers by itself, if they want that.
    pub auto_send: Duration,
    /// Where the refs of an ask lead, by their name: an address with `{}` in the place of the ref's text.
    pub ref_links: BTreeMap<String, String>,
    /// What the owner's page speaks.
    pub language: Language,
    /// Whether the owner's answer wakes the closed session that has asked, where its project says nothing else.
    pub wake: bool,
}

/// One variant per variable, so the message names what to fix.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{PORT}={0:?} is not a port (0-65535)")]
    Port(String),
    #[error("{HOME_BIND}={0:?} is not an IP address")]
    HomeBind(String),
    #[error("{OUTSIDE_PORT}={0:?} is not a port (0-65535)")]
    OutsidePort(String),
    #[error("{OUTSIDE_PORT} and {PORT} are both {0}: the door with a key and the one without need a port each")]
    OnePort(u16),
    #[error("{BIND}={0:?} is not an IP address")]
    Bind(String),
    #[error("{DATA_DIR} is empty")]
    DataDir,
    #[error("{ALLOWED_HOSTS}: {0:?} is not a host name or IP address")]
    AllowedHost(String),
    #[error("{DRAIN_SECS}={0:?} is not a whole number of seconds")]
    DrainSecs(String),
    #[error("{HEADER_TIMEOUT_SECS}={0:?} is not a whole number of seconds from 1")]
    HeaderTimeoutSecs(String),
    #[error("{MAX_CONNECTIONS}={0:?} is not a connection count from 1")]
    MaxConnections(String),
    #[error("{WRITE_TIMEOUT_SECS}={0:?} is not a whole number of seconds from 1")]
    WriteTimeoutSecs(String),
    #[error("{BODY_TIMEOUT_SECS}={0:?} is not a whole number of seconds from 1")]
    BodyTimeoutSecs(String),
    #[error("{BLOB_QUOTA_MIB}={0:?} is not a whole number of MiB from 1")]
    BlobQuotaMib(String),
    #[error("{MAX_PUSH_MIB}={0:?} is not a whole number of MiB from 1 to {MOST_MAX_PUSH_MIB}")]
    MaxPushMib(String),
    #[error("{BACKUP_DIR} is empty")]
    BackupDir,
    #[error("{AUTO_SEND_SECS}={0:?} is not a whole number of seconds from {LEAST_AUTO_SEND_SECS}")]
    AutoSendSecs(String),
    #[error(
        "{REF_LINKS}: {0:?} is not a link such as issue=https://tracker.example/issues/{{}}: the name of a ref, \
         and a web address with one {{}} behind its host. A space stands between two links"
    )]
    RefLink(String),
    #[error("{REF_LINKS} says twice where {0} leads")]
    RefLinkTwice(String),
    #[error("{LANGUAGE}={0:?} is not a language of the page: {known}", known = language_codes())]
    Language(String),
    #[error("{WAKE}={0:?} is neither on nor off")]
    Wake(String),
    #[error("{PANE}={0:?} is neither on nor off")]
    Pane(String),
    #[error("{0} is not valid UTF-8")]
    NotUnicode(String),
}

impl Default for Config {
    fn default() -> Self {
        Config {
            port: DEFAULT_PORT,
            home_bind: DEFAULT_BIND,
            outside_port: None,
            bind: DEFAULT_BIND,
            data_dir: PathBuf::from(DEFAULT_DATA_DIR),
            allowed_hosts: Vec::new(),
            drain: Duration::from_secs(DEFAULT_DRAIN_SECS),
            header_timeout: Duration::from_secs(DEFAULT_HEADER_TIMEOUT_SECS.into()),
            max_connections: DEFAULT_MAX_CONNECTIONS,
            write_timeout: Duration::from_secs(DEFAULT_WRITE_TIMEOUT_SECS.into()),
            body_timeout: Duration::from_secs(DEFAULT_BODY_TIMEOUT_SECS.into()),
            blob_quota: DEFAULT_BLOB_QUOTA,
            max_push: DEFAULT_MAX_PUSH_MIB * MIB,
            project_name: None,
            backup_dir: None,
            auto_send: Duration::from_secs(DEFAULT_AUTO_SEND_SECS.into()),
            ref_links: BTreeMap::new(),
            language: Language::default(),
            wake: true,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_vars(variables()?)
    }

    /// For a command that looks into a board's data: without `KEELBOARD_DATA_DIR`, the board of the project
    /// that it is called in, or the one for all projects.
    pub fn from_env_or_project() -> Result<Self, ConfigError> {
        let mut vars = variables()?;
        if !vars.contains_key(DATA_DIR) {
            let here = std::env::current_dir().ok();
            let board = match here.map(|here| project::place(&here)) {
                Some(Place::Own(project)) => Some(project),
                _ => project::the_board(),
            };
            for (name, value) in board.iter().filter_map(Project::for_the_board).flatten() {
                vars.entry(name).or_insert(value);
            }
        }
        Self::from_vars(vars)
    }

    /// Parses an explicit variable set; `from_env` passes the process environment.
    pub fn from_vars<K, V>(vars: impl IntoIterator<Item = (K, V)>) -> Result<Self, ConfigError>
    where
        K: Into<String>,
        V: Into<String>,
    {
        let vars: HashMap<String, String> = vars
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        let mut config = Config::default();
        config.read_doors(&vars)?;
        if let Some(v) = vars.get(DATA_DIR) {
            if v.is_empty() {
                return Err(ConfigError::DataDir);
            }
            config.data_dir = PathBuf::from(v);
        }
        if let Some(v) = vars.get(BACKUP_DIR) {
            if v.is_empty() {
                return Err(ConfigError::BackupDir);
            }
            config.backup_dir = Some(PathBuf::from(v));
        }
        if let Some(v) = vars.get(DRAIN_SECS) {
            let secs = v.parse().map_err(|_| ConfigError::DrainSecs(v.clone()))?;
            config.drain = Duration::from_secs(secs);
        }
        if let Some(v) = vars.get(HEADER_TIMEOUT_SECS) {
            config.header_timeout =
                timeout_secs(v).ok_or_else(|| ConfigError::HeaderTimeoutSecs(v.clone()))?;
        }
        if let Some(v) = vars.get(WRITE_TIMEOUT_SECS) {
            config.write_timeout =
                timeout_secs(v).ok_or_else(|| ConfigError::WriteTimeoutSecs(v.clone()))?;
        }
        if let Some(v) = vars.get(BODY_TIMEOUT_SECS) {
            config.body_timeout =
                timeout_secs(v).ok_or_else(|| ConfigError::BodyTimeoutSecs(v.clone()))?;
        }
        if let Some(v) = vars.get(BLOB_QUOTA_MIB) {
            let mib = v.parse::<u64>().ok().filter(|&n| n > 0);
            let bytes = mib.and_then(|n| n.checked_mul(MIB));
            config.blob_quota = bytes.ok_or_else(|| ConfigError::BlobQuotaMib(v.clone()))?;
        }
        if let Some(v) = vars.get(MAX_PUSH_MIB) {
            let mib = v.parse::<u64>().ok();
            let mib = mib.filter(|n| (1..=MOST_MAX_PUSH_MIB).contains(n));
            config.max_push = mib.ok_or_else(|| ConfigError::MaxPushMib(v.clone()))? * MIB;
        }
        if let Some(v) = vars.get(MAX_CONNECTIONS) {
            let n = v.parse::<usize>().ok();
            let n = n.filter(|n| (1..=Semaphore::MAX_PERMITS).contains(n));
            config.max_connections = n.ok_or_else(|| ConfigError::MaxConnections(v.clone()))?;
        }
        if let Some(v) = vars.get(WAKE) {
            config.wake = switch(v).ok_or_else(|| ConfigError::Wake(v.clone()))?;
        }
        // The board has no use for it. Written down with its settings, it is for the plugin (`hook::pane`).
        if let Some(v) = vars.get(PANE) {
            switch(v).ok_or_else(|| ConfigError::Pane(v.clone()))?;
        }
        config.read_page(&vars)?;
        Ok(config)
    }

    fn read_doors(&mut self, vars: &HashMap<String, String>) -> Result<(), ConfigError> {
        if let Some(v) = vars.get(PORT) {
            self.port = v.parse().map_err(|_| ConfigError::Port(v.clone()))?;
        }
        if let Some(v) = vars.get(HOME_BIND) {
            self.home_bind = v.parse().map_err(|_| ConfigError::HomeBind(v.clone()))?;
        }
        if let Some(v) = vars.get(OUTSIDE_PORT) {
            let port = v.parse().map_err(|_| ConfigError::OutsidePort(v.clone()))?;
            if port != 0 && port == self.port {
                return Err(ConfigError::OnePort(port));
            }
            self.outside_port = Some(port);
        }
        if let Some(v) = vars.get(BIND) {
            self.bind = v.parse().map_err(|_| ConfigError::Bind(v.clone()))?;
        }
        if let Some(v) = vars.get(ALLOWED_HOSTS) {
            self.allowed_hosts = parse_hosts(v)?;
        }
        Ok(())
    }

    /// Whether the board is meant for other devices and has no door for them.
    pub(crate) fn lacks_outside_door(&self) -> bool {
        let mut names = self.allowed_hosts.iter();
        self.outside_port.is_none() && names.any(|name| !LOOPBACK.contains(&&**name))
    }

    /// What only the owner's page goes by.
    fn read_page(&mut self, vars: &HashMap<String, String>) -> Result<(), ConfigError> {
        if let Some(v) = vars.get(AUTO_SEND_SECS) {
            let time = timeout_secs(v).filter(|t| t.as_secs() >= LEAST_AUTO_SEND_SECS);
            self.auto_send = time.ok_or_else(|| ConfigError::AutoSendSecs(v.clone()))?;
        }
        self.project_name = vars
            .get(PROJECT_NAME)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        if let Some(v) = vars.get(REF_LINKS) {
            self.ref_links = parse_ref_links(v)?;
        }
        if let Some(v) = vars.get(LANGUAGE) {
            let known = Language::from_code(v);
            self.language = known.ok_or_else(|| ConfigError::Language(v.clone()))?;
        }
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join(DB_FILE)
    }
}

/// Only our image should set it.
pub(crate) fn has_home_bind() -> bool {
    std::env::var_os(HOME_BIND).is_some()
}

/// Where the connections of this computer's projects are written down.
pub(crate) fn home_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    home.filter(|home| home.is_absolute())
}

/// Where Claude's desktop app keeps a file for each of its sessions, on macOS. Nobody has looked yet where that is on
/// Linux and Windows, and without such a folder there is nothing to read.
pub(crate) fn app_sessions() -> Option<PathBuf> {
    let folder = "Library/Application Support/Claude/claude-code-sessions";
    Some(home_folder()?.join(folder))
}

/// The `KEELBOARD_*` variables of this process.
fn variables() -> Result<HashMap<String, String>, ConfigError> {
    let mut vars = HashMap::new();
    for (name, value) in std::env::vars_os() {
        let Some(name) = name.to_str().filter(|n| n.starts_with("KEELBOARD_")) else {
            continue;
        };
        let value = value
            .into_string()
            .map_err(|_: OsString| ConfigError::NotUnicode(name.into()))?;
        vars.insert(name.to_owned(), value);
    }
    Ok(vars)
}

/// Whole seconds from 1. u32: the timers add it to an `Instant`, which panics on overflow.
fn timeout_secs(v: &str) -> Option<Duration> {
    let secs = v.parse::<u32>().ok().filter(|&s| s > 0)?;
    Some(Duration::from_secs(secs.into()))
}

/// Comma-separated names or IP literals, no ports and no wildcards: each one is an exact match.
fn parse_hosts(list: &str) -> Result<Vec<String>, ConfigError> {
    list.split(',')
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .map(|h| {
            let bare = h.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
            let ip = bare.unwrap_or(h).parse::<IpAddr>().ok();
            match ip {
                Some(ip) => Ok(ip.to_string()),
                None if is_dns_name(h) => Ok(h.to_ascii_lowercase()),
                None => Err(ConfigError::AllowedHost(h.into())),
            }
        })
        .collect()
}

pub(crate) fn switch(v: &str) -> Option<bool> {
    match v {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn language_codes() -> String {
    Language::ALL.map(Language::code).join(", ")
}

/// `issue=https://tracker.example/issues/{}`, with a space or a new line before the next one: no address has either.
pub(crate) fn parse_ref_links(list: &str) -> Result<BTreeMap<String, String>, ConfigError> {
    let mut links = BTreeMap::new();
    for link in list.split_whitespace() {
        let known = link.split_once('=');
        let known = known.filter(|(name, address)| is_ref_name(name) && takes_a_ref(address));
        let (name, address) = known.ok_or_else(|| ConfigError::RefLink(link.into()))?;
        if links.insert(name.to_owned(), address.to_owned()).is_some() {
            return Err(ConfigError::RefLinkTwice(name.into()));
        }
    }
    Ok(links)
}

/// As `refs` in `schema/question.schema.json` names its entries.
fn is_ref_name(name: &str) -> bool {
    name.len() <= 32
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The text of a ref comes from an agent, so it stands behind the host and can't change where the link leads.
fn takes_a_ref(address: &str) -> bool {
    let rest = address.strip_prefix("https://");
    let Some(rest) = rest.or_else(|| address.strip_prefix("http://")) else {
        return false;
    };
    let (site, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    is_site(site) && path.matches("{}").count() == 1
}

/// A host with or without a port, as a browser reads it too: else no ref would ever become a link.
fn is_site(site: &str) -> bool {
    let (host, port) = match site.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, port),
        _ => (site, "0"),
    };
    let ends_in_number = |h: &str| {
        let last = h.rsplit('.').next().unwrap_or_default();
        last.bytes().all(|b| b.is_ascii_digit())
    };
    let is_host = match host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(ip) => ip.parse::<Ipv6Addr>().is_ok(),
        None if ends_in_number(host) => host.parse::<Ipv4Addr>().is_ok(),
        None => is_dns_name(host),
    };
    is_host && port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
}

fn is_dns_name(h: &str) -> bool {
    h.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_bind_loopback() {
        let c = Config::from_vars(Vec::<(String, String)>::new()).unwrap();
        assert_eq!(c, Config::default());
        assert_eq!((c.home_bind, c.port), (Ipv4Addr::LOCALHOST.into(), 8080));
        assert_eq!((c.bind, c.outside_port), (Ipv4Addr::LOCALHOST.into(), None));
        assert_eq!(c.db_path(), PathBuf::from("./data/board.db"));
        assert_eq!(c.drain, Duration::from_secs(8));
        assert_eq!(c.header_timeout, Duration::from_secs(30));
        assert_eq!(c.max_connections, 256);
        assert_eq!(c.write_timeout, Duration::from_secs(30));
        assert_eq!(c.body_timeout, Duration::from_secs(30));
        assert_eq!(c.blob_quota, 1 << 30);
        assert_eq!(c.project_name, None);
        assert_eq!(c.backup_dir, None);
        assert_eq!(c.auto_send, Duration::from_secs(180));
    }

    #[test]
    fn every_variable_overrides() {
        let c = Config::from_vars([
            (PORT, "0"),
            (DATA_DIR, "/data"),
            (ALLOWED_HOSTS, " Mac.Tailnet.ts.net, [::1],10.0.0.2 ,"),
            (DRAIN_SECS, "0"),
            (HEADER_TIMEOUT_SECS, "2"),
            (MAX_CONNECTIONS, "1"),
            (WRITE_TIMEOUT_SECS, "3"),
            (BODY_TIMEOUT_SECS, "4"),
            (BLOB_QUOTA_MIB, "5"),
            (PROJECT_NAME, " Guest shop "),
            (BACKUP_DIR, "/backups"),
            (AUTO_SEND_SECS, "10"),
            ("KEELBOARD_ROLE", "coordinator"),
        ])
        .unwrap();
        assert_eq!(c.port, 0);
        assert_eq!(c.db_path(), PathBuf::from("/data/board.db"));
        assert_eq!(c.allowed_hosts, ["mac.tailnet.ts.net", "::1", "10.0.0.2"]);
        assert_eq!(c.drain, Duration::ZERO);
        assert_eq!(c.header_timeout, Duration::from_secs(2));
        assert_eq!(c.max_connections, 1);
        assert_eq!(c.write_timeout, Duration::from_secs(3));
        assert_eq!(c.body_timeout, Duration::from_secs(4));
        assert_eq!(c.blob_quota, 5 << 20);
        assert_eq!(c.project_name.as_deref(), Some("Guest shop"));
        assert_eq!(c.backup_dir, Some(PathBuf::from("/backups")));
        assert_eq!(c.auto_send, Duration::from_secs(10));
        let blank = Config::from_vars([(PROJECT_NAME, " ")]).unwrap();
        assert_eq!(blank.project_name, None);
    }

    #[test]
    fn the_time_to_send_by_itself_is_at_least_ten_seconds() {
        for v in ["", "0", "9", "4294967296", "3m"] {
            let bad = Config::from_vars([(AUTO_SEND_SECS, v)]).unwrap_err();
            assert_eq!(bad, ConfigError::AutoSendSecs(v.into()));
        }
    }

    #[test]
    fn an_unknown_language_stops_the_start_and_names_the_known_ones() {
        let speaks = |v: &str| Config::from_vars([(LANGUAGE, v)]).map(|c| c.language);
        assert_eq!(Config::default().language, Language::English);
        assert_eq!(speaks("uk"), Ok(Language::Ukrainian));
        assert_eq!(speaks("ru"), Ok(Language::Russian));
        let refused = speaks("ua").unwrap_err();
        assert_eq!(refused, ConfigError::Language("ua".into()));
        let says = "KEELBOARD_LANGUAGE=\"ua\" is not a language of the page: en, uk, ru";
        assert_eq!(refused.to_string(), says);
        assert!(speaks("").is_err());
    }

    #[test]
    fn a_ref_link_is_a_web_address_that_takes_the_ref_behind_its_host() {
        let links = |v: &str| Config::from_vars([(REF_LINKS, v)]).map(|c| c.ref_links);
        let two =
            links(" issue=https://tracker.example/issues/{}\n pr=http://[::1]:3000/?pr={}#top ")
                .unwrap();
        assert_eq!(two["issue"], "https://tracker.example/issues/{}");
        assert_eq!(two["pr"], "http://[::1]:3000/?pr={}#top");
        assert_eq!(two.len(), 2);
        assert_eq!(links(""), Ok(Config::default().ref_links));
        for bad in [
            "https://tracker.example/issues/{}",
            "issue=https://tracker.example/issues/",
            "issue=https://tracker.example/{}/{}",
            "issue=https://{}.example/issues",
            "issue=https://tracker.example:{}",
            "issue=https://tracker.example@evil.example/{}",
            "issue=https:///{}",
            "issue=https://:443/{}",
            "issue=https://tracker.example:/{}",
            "issue=https://tracker.example:99999/{}",
            "issue=https://tracker.example:+80/{}",
            "issue=https://[/{}",
            "issue=http://::1/{}",
            "issue=http://10.0.0.999/{}",
            "issue=javascript:alert({})",
            "issue=data:text/html,{}",
            "issue=//tracker.example/{}",
            "1issue=https://tracker.example/{}",
            "=https://tracker.example/{}",
        ] {
            assert_eq!(links(bad), Err(ConfigError::RefLink(bad.into())), "{bad}");
        }
        for site in ["localhost:3000", "10.0.0.7", "[::1]", "[::1]:3000"] {
            assert!(
                links(&format!("issue=http://{site}/{{}}")).is_ok(),
                "{site}"
            );
        }
        let twice = links("pr=https://a.example/{} pr=https://b.example/{}").unwrap_err();
        assert_eq!(twice, ConfigError::RefLinkTwice("pr".into()));
        let says = links("issue").unwrap_err().to_string();
        assert!(
            says.contains("issue=https://tracker.example/issues/{}"),
            "{says}"
        );
    }

    /// Whoever opened the board to their network without Docker had set `KEELBOARD_BIND`. That must not open
    /// the door without a key.
    #[test]
    fn an_address_for_the_network_leaves_the_home_door_on_this_computer() {
        let c = Config::from_vars([(BIND, "0.0.0.0"), (OUTSIDE_PORT, "0")]).unwrap();
        assert_eq!(
            (c.bind.to_string(), c.outside_port),
            ("0.0.0.0".into(), Some(0))
        );
        assert!(c.home_bind.is_loopback());
        let image = Config::from_vars([(HOME_BIND, "0.0.0.0")]).unwrap();
        assert!(image.home_bind.is_unspecified() && image.bind.is_loopback());
        for (name, bad) in [(HOME_BIND, "localhost"), (OUTSIDE_PORT, "")] {
            let refused = Config::from_vars([(name, bad)]).unwrap_err().to_string();
            assert!(refused.starts_with(name), "{refused}");
        }
        let one = Config::from_vars([(PORT, "8081"), (OUTSIDE_PORT, "8081")]).unwrap_err();
        assert_eq!(one, ConfigError::OnePort(8081));
        let one = Config::from_vars([(OUTSIDE_PORT, "8080")]).unwrap_err();
        assert_eq!(one, ConfigError::OnePort(8080));
    }

    #[test]
    fn each_bad_value_names_its_variable() {
        let bad = |k: &str, v: &str| Config::from_vars([(k, v)]).unwrap_err();
        assert_eq!(
            bad(BIND, "localhost"),
            ConfigError::Bind("localhost".into())
        );
        assert_eq!(bad(PORT, "65536"), ConfigError::Port("65536".into()));
        assert_eq!(bad(PORT, ""), ConfigError::Port(String::new()));
        assert_eq!(bad(DATA_DIR, ""), ConfigError::DataDir);
        assert_eq!(bad(DRAIN_SECS, "-1"), ConfigError::DrainSecs("-1".into()));
        for v in ["0", "-1", "4294967296", "1.5"] {
            assert_eq!(
                bad(HEADER_TIMEOUT_SECS, v),
                ConfigError::HeaderTimeoutSecs(v.into())
            );
            assert_eq!(
                bad(WRITE_TIMEOUT_SECS, v),
                ConfigError::WriteTimeoutSecs(v.into())
            );
            assert_eq!(
                bad(BODY_TIMEOUT_SECS, v),
                ConfigError::BodyTimeoutSecs(v.into())
            );
        }
        for v in ["0", "-1", "", "17592186044416"] {
            assert_eq!(bad(BLOB_QUOTA_MIB, v), ConfigError::BlobQuotaMib(v.into()));
        }
        let over = (Semaphore::MAX_PERMITS + 1).to_string();
        for v in ["0", "-1", "", over.as_str()] {
            assert_eq!(
                bad(MAX_CONNECTIONS, v),
                ConfigError::MaxConnections(v.into())
            );
        }
        assert!(bad(PORT, "x").to_string().starts_with("KEELBOARD_PORT="));
    }

    #[test]
    fn a_push_never_takes_a_file_too_big_for_an_export() {
        let push = |v: &str| Config::from_vars([(MAX_PUSH_MIB, v)]).map(|c| c.max_push);
        assert_eq!(Config::default().max_push, 64 << 20);
        assert_eq!(push("1"), Ok(1 << 20));
        assert_eq!(push("953"), Ok(953 << 20));
        assert!(push("953").unwrap() < 1_000_000_000);
        for v in ["0", "-1", "", "954"] {
            assert_eq!(push(v), Err(ConfigError::MaxPushMib(v.into())));
        }
    }

    /// Unset is the default place; an empty value is a mistake, such as an unset variable in a script.
    #[test]
    fn an_empty_backup_dir_is_refused() {
        let refused = Config::from_vars([(BACKUP_DIR, "")]).unwrap_err();
        assert_eq!(refused, ConfigError::BackupDir);
    }

    #[test]
    fn allowed_hosts_refuse_wildcards_ports_and_urls() {
        for h in [
            "*",
            "*.ts.net",
            "evil.example:80",
            "http://evil.example",
            "a..b",
            "-a.b",
        ] {
            assert_eq!(
                Config::from_vars([(ALLOWED_HOSTS, h)]).unwrap_err(),
                ConfigError::AllowedHost(h.into()),
                "{h}"
            );
        }
    }
}
