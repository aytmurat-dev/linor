//! Fixed names, paths, ports and limits (section B of the plan).

include!(concat!(env!("OUT_DIR"), "/build_time.rs"));

/// Commit of a package; `+` marks changes that are not in it. Two builds may have one version.
pub const BUILD: &str = match option_env!("LINOR_COMMIT") {
    Some(commit) => commit,
    None => "dev",
};

// B.2 names
pub const PRODUCT: &str = "Linor";
pub const TEACHER_NAME: &str = "Linor Teacher";
pub const TEACHER_EXE: &str = "linor-teacher.exe";
pub const TEACHER_IDENTIFIER: &str = "uz.linor.teacher";
pub const STUDENT_NAME: &str = "Linor Student";
pub const SERVICE_NAME: &str = "LinorAgent";
pub const SERVICE_DISPLAY_NAME: &str = "Linor Student Agent";
pub const LAUNCHER_EXE: &str = "linor-launcher.exe";
pub const AGENT_EXE: &str = "linor-agent.exe";
pub const HELPER_EXE: &str = "linor-helper.exe";
pub const STUDENT_UI_EXE: &str = "linor-student-ui.exe";
pub const STUDENT_IDENTIFIER: &str = "uz.linor.student";
pub const NMH_EXE: &str = "linor-nmh.exe";
pub const NMH_HOST: &str = "uz.linor.guard";
pub const SETUP_EXE: &str = "linor-student-setup.exe";
pub const EXTENSION_NAME: &str = "Linor Guard";
/// Identifiers that the stores give; empty: not published yet (B-6).
pub const EXT_ID_CHROME: &str = "";
pub const EXT_ID_EDGE: &str = "";
/// Identifier of `build:dev`; it follows from the key in `extension/scripts/build.mjs`.
pub const EXT_ID_DEV: &str = "chbkjfhmjhanneloicelnbehpffmbgef";
pub const RELAY_NAME: &str = "Linor Relay";
pub const TASK_WATCHDOG: &str = "LinorWatchdog";
pub const TASK_MAINTENANCE: &str = "LinorMaintenance";
/// Beginning of the name; the rest is random (V04S-01).
pub const LOCK_DESKTOP: &str = "LinorLock";
/// Codes of `StatusData::problems`; the texts are `problem.<code>`.
pub const PROBLEM_LOCK: &str = "lock";
pub const PROBLEM_HELPER: &str = "helper";
/// The program of the student: messages, files, the login.
pub const PROBLEM_UI: &str = "ui";
pub const PROBLEM_DNS_CLOSED: &str = "dns_closed";
pub const PROBLEM_DNS_ADAPTER: &str = "dns_adapter";
pub const PROBLEM_DB: &str = "db";
/// The proxy of the user stays open to changes: it is the only one on the computer.
pub const PROBLEM_PROXY: &str = "proxy_open";
/// Sections of sites are blocked by the extension only, and the open browser has none.
pub const PROBLEM_EXTENSION: &str = "extension";
/// The student works on a desktop that no picture shows.
pub const PROBLEM_DESKTOP: &str = "desktop";
/// A program hides its window from the pictures.
pub const PROBLEM_WINDOW: &str = "window";
/// A program keeps the clipboard, so an exam cannot empty it.
pub const PROBLEM_CLIPBOARD: &str = "clipboard";
/// The student works in the account of an administrator: nothing can be restricted there.
pub const PROBLEM_ADMIN: &str = "student_admin";
/// The group policy of the school decides a value that a restriction of Linor needs.
pub const PROBLEM_FOREIGN: &str = "group_policy";
pub const PROBLEMS: [&str; 13] = [
    PROBLEM_LOCK,
    PROBLEM_HELPER,
    PROBLEM_UI,
    PROBLEM_DNS_CLOSED,
    PROBLEM_DNS_ADAPTER,
    PROBLEM_DB,
    PROBLEM_PROXY,
    PROBLEM_EXTENSION,
    PROBLEM_DESKTOP,
    PROBLEM_WINDOW,
    PROBLEM_CLIPBOARD,
    PROBLEM_ADMIN,
    PROBLEM_FOREIGN,
];
pub const STOP_EVENT: &str = r"Global\LinorAgentStop";

// B.3 paths
pub const INSTALL_DIR: &str = r"C:\Program Files\Linor\Student";
pub const DATA_DIR: &str = r"C:\ProgramData\Linor\Student";
pub const DATA_PARENT_DIR: &str = r"C:\ProgramData\Linor";
/// In `DATA_PARENT_DIR`.
pub const SETUP_LOG_FILE: &str = "setup.log";
pub const DIAG_FILE: &str = "linor-diag.zip";
/// Development override for [`DATA_DIR`].
pub const DATA_DIR_ENV: &str = "LINOR_DATA_DIR";
pub const BIN_DIR: &str = "bin";
pub const STATE_DIR: &str = "state";
pub const TEMPLATES_DIR: &str = "templates";
pub const LISTS_DIR: &str = "lists";
pub const DB_DIR: &str = "db";
pub const LOGS_DIR: &str = "logs";
/// Next to the logs; the word `debug` in it asks for detailed ones after the next start.
pub const LOG_LEVEL_FILE: &str = "log-level";
pub const UPDATES_DIR: &str = "updates";
pub const TMP_DIR: &str = "tmp";
pub const CURRENT_FILE: &str = "current.txt";
pub const PREVIOUS_FILE: &str = "previous.txt";
/// The version that has worked long enough; an early failure is not its fault.
pub const PROVED_FILE: &str = "proved.txt";
pub const IDENTITY_FILE: &str = "identity.key";
/// Which computer the identity was created on.
pub const MACHINE_FILE: &str = "identity.machine";
pub const ROOM_FILE: &str = "room.json";
pub const MEMBERSHIP_FILE: &str = "membership.json";
/// The policy before the present one.
pub const POLICY_PREV_FILE: &str = "policy_base.prev.json";
pub const POLICY_BASE_FILE: &str = "policy_base.json";
/// Exists while the sound of the computer is off: Windows remembers that over a restart.
pub const MUTED_FILE: &str = "muted";
pub const POLICY_LESSON_FILE: &str = "policy_lesson.json";
pub const ROSTER_FILE: &str = "roster.json";
pub const UPSTREAM_DNS_FILE: &str = "upstream_dns.json";
pub const COUNTERS_FILE: &str = "counters.json";
/// Key in `counters.json`: `closed` or `open`.
pub const COUNTER_FAIL_MODE: &str = "fail_mode";
/// File in `tmp`: time of the last sign of life of the agent.
pub const HEARTBEAT_FILE: &str = "heartbeat";
pub const AGENT_DB_FILE: &str = "linor.sqlite";
pub const NMH_PIPE_FILE: &str = "nmh-pipe.txt";
/// Teacher data directory below `%LOCALAPPDATA%`; versions up to 0.9.1 used `%APPDATA%`.
pub const TEACHER_DIR: &str = r"Linor\Teacher";
pub const TEACHER_DB_FILE: &str = "teacher.sqlite";
pub const TEACHER_KEY_FILE: &str = "teacher_key.bin";
pub const ORG_KEY_FILE: &str = "org_key.json";
/// Key of a deputy administrator, encrypted with the password; before the first password it is
/// in the other file, like the key of the teacher.
pub const ADMIN_KEY_FILE: &str = "admin_key.json";
pub const ADMIN_SEED_FILE: &str = "admin_seed.bin";

// B.3 registry
pub const REG_KEY: &str = r"SOFTWARE\Linor\Student";
pub const REG_INSTALL_DIR: &str = "InstallDir";
pub const REG_DATA_DIR: &str = "DataDir";
pub const REG_LAUNCHER_VERSION: &str = "LauncherVersion";
pub const REG_LAN_RANGES: &str = "LanRanges";

// B.3 ACL
pub const SID_SYSTEM: &str = "S-1-5-18";
pub const SID_ADMINS: &str = "S-1-5-32-544";
pub const SID_USERS: &str = "S-1-5-32-545";

// B.3 pipes: a random suffix is added to every prefix at agent start.
pub const PIPE_HELPER: &str = r"\\.\pipe\linor-helper";
pub const PIPE_UI: &str = r"\\.\pipe\linor-ui";
pub const PIPE_NMH: &str = r"\\.\pipe\linor-nmh";
pub const SDDL_HELPER: &str = "D:P(A;;GA;;;SY)";
pub const SDDL_UI: &str = "D:P(A;;GA;;;SY)(A;;0x12018b;;;IU)";
pub const SDDL_NMH: &str = SDDL_UI;
pub const NMH_MAX_CLIENTS: usize = 8;
/// `FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES`.
pub const PIPE_CLIENT_ACCESS: u32 = 0x0012_018b;

// B.4 ports and network names
pub const PORT_LAN: u16 = 47801;
pub const PORT_NET: u16 = 47800;
/// Relay offered to every room. Empty until the server exists (B-7).
pub const DEFAULT_RELAY_URL: &str = "";
pub const PORT_DISCOVERY: u16 = 47802;
pub const ALPN_SESSION: &[u8] = b"linor/session/1";
pub const ALPN_ADMIN: &[u8] = b"linor/admin/1";
pub const ALPN_PEER: &[u8] = b"linor/peer/1";
pub const FW_LAN: &str = "Linor LAN";
pub const FW_DISCOVERY: &str = "Linor Discovery";
pub const FW_NET: &str = "Linor Net";
/// TCP and UDP.
pub const FW_BLOCK_DOT: [&str; 2] = ["Linor Block DoT TCP", "Linor Block DoT UDP"];
pub const FW_BLOCK_DNS: [&str; 2] = ["Linor Block DNS TCP", "Linor Block DNS UDP"];
/// `fw_dns_trick_ok` (Stage 0.7) is not measured yet, so the DNS rules are not made.
pub const FW_DNS_TRICK_OK: bool = false;
/// `applocker_ok` (5.6.1) is not measured on Windows 11 yet: the agent leaves AppLocker alone
/// and the teacher application does not let it be switched on.
pub const APPLOCKER_OK: bool = false;
pub const PORT_DNS: u16 = 53;
pub const PORT_DOT: u16 = 853;
/// Programs that neither the policy nor a lesson closes when their file is in a folder of
/// Windows or of the programs; also every `linor-` program.
pub const PROTECTED_EXE: &[&str] = &[
    "explorer.exe",
    "csrss.exe",
    "winlogon.exe",
    "dwm.exe",
    "svchost.exe",
    "applicationframehost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "textinputhost.exe",
    "runtimebroker.exe",
    "lockapp.exe",
    "logonui.exe",
    "userinit.exe",
    "conhost.exe",
    "msedgewebview2.exe",
    "lsass.exe",
    "services.exe",
    "smss.exe",
    "wininit.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "fontdrvhost.exe",
];
/// Address of `site.open` (7.5.1).
pub const SITE_URL_MAX: usize = 2000;
/// A program that does not close by itself is ended (7.5.3).
pub const APP_CLOSE_MS: u64 = 5_000;
/// The sound is turned off again so often (7.5.4).
pub const MUTE_INTERVAL_MS: u64 = 2_000;
/// During an exam the clipboard is emptied so often (7.9.4).
pub const CLIPBOARD_INTERVAL_MS: u64 = 1_000;
/// Without an event for this time the remote control ends (7.8.4).
pub const INPUT_SILENCE_MS: u64 = 10_000;
/// The voice of the teacher: Opus, one channel (6.7).
pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u8 = 1;
/// Packets of 20 ms that wait for a slow receiver; then the oldest are dropped.
pub const AUDIO_QUEUE: usize = 50;
/// Far above a packet of the voice at 24 kbit/s.
pub const AUDIO_PACKET_MAX: usize = 4_000;
/// The teacher application sends a sign of life so often.
pub const INPUT_ALIVE_MS: u64 = 3_000;
pub const APP_GUARD_INTERVAL_MS: u64 = 2_000;
/// One program is written to the log and shown to the student once in this time.
pub const APP_BLOCK_LOG_MS: i64 = 30_000;
/// The wanted AppLocker policy is compared with the one in force so often.
pub const APPLOCKER_INTERVAL_MS: u64 = 2_000;
/// The events of AppLocker are read so often (5.6.8).
pub const APPLOCKER_READ_MS: u64 = 120_000;
/// One file stopped by AppLocker is written to the log once in this time.
pub const APPLOCKER_LOG_MS: i64 = 600_000;
/// Blocked starts of the student UI in a row that end the enforcement (5.6.7).
pub const APPLOCKER_UI_TRIES: u32 = 3;
/// File in `tmp` with the policy on its way to Windows.
/// The policy that the school had before Linor.
pub const APPLOCKER_BEFORE_FILE: &str = "applocker_before.xml";
pub const APPLOCKER_FILE: &str = "applocker.xml";
/// Addresses of the DNS proxy, UDP and TCP (Phase 2).
pub const DNS_PROXY_V4: &str = "127.0.0.1:53";
pub const DNS_PROXY_V6: &str = "[::1]:53";
pub const DNS_PORT: u16 = 53;
/// Upstream servers when none can be found (2.4.5).
pub const DNS_FALLBACK: &[&str] = &["1.1.1.1", "8.8.8.8"];
/// Remote networks allowed by the LAN firewall rules (1.5.13).
pub const LAN_RANGES: &[&str] = &[
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "100.64.0.0/10",
    "fc00::/7",
    "fe80::/10",
];

// B.5 time and size limits
pub const DISCOVERY_INTERVAL_MS: u64 = 5_000;
pub const AGENT_OFFLINE_AFTER_MS: i64 = 15_000;
pub const STATUS_POLL_MS: u64 = 5_000;
/// A distributor looks for its targets this long (6.6.3).
pub const PEER_SEARCH_MS: u64 = 3_000;
/// Validity of a grant.
pub const GRANT_MS: i64 = 4 * 3_600_000;
pub const RPC_TIMEOUT_MS: u64 = 10_000;
pub const LESSON_TTL_MS: u64 = 120_000;
pub const LESSON_RENEW_MS: u64 = 30_000;
pub const LESSON_LAYER_MAX_MS: i64 = 28_800_000;
pub const PERMIT_SKEW_MS: i64 = 86_400_000;
pub const THUMB_DEFAULT_INTERVAL_MS: u64 = 1_000;
/// `interval_ms` in a room with more than `THUMB_MANY` computers (4.2.5).
pub const THUMB_SLOW_INTERVAL_MS: u64 = 2_000;
pub const THUMB_MANY: usize = 20;
pub const FULL_FRAME_EVERY_MS: u64 = 10_000;
pub const LOG_SYNC_INTERVAL_MS: u64 = 60_000;
pub const ENSURE_STATE_INTERVAL_MS: u64 = 600_000;
/// Check of the adapters and the heartbeat (2.4).
pub const DNS_GUARD_INTERVAL_MS: u64 = 5_000;
pub const HEARTBEAT_INTERVAL_MS: i64 = 30_000;
pub const HEARTBEAT_STALE_MS: i64 = 180_000;
pub const WATCHDOG_INTERVAL_MIN: u32 = 5;
pub const MAX_JSON_FRAME: usize = 1_048_576;
pub const MAX_BIN_FRAME: usize = 8_388_608;
pub const TILE_SIZE: u32 = 128;
/// `screen_view_max_fps` of Stage 0.5 is not measured: this is the smaller of both answers.
pub const SCREEN_VIEW_MAX_FPS: u32 = 5;
/// `channel_mode` of Stage 0.8 is not measured: `raw` is assumed.
pub const CHANNEL_BASE64: bool = false;
/// Waiting for one small picture of the helper (4.1.6).
pub const THUMB_WAIT_MS: u64 = 3_000;
/// A view ends when one frame takes longer (4.4.3).
pub const VIEW_WRITE_MS: u64 = 5_000;
/// Sweep period for manually entered address ranges (E.2).
pub const SCAN_SWEEP_MS: u64 = 60_000;
pub const SCAN_SWEEP_IDLE_MS: u64 = 300_000;
/// Most addresses one room may list.
pub const SCAN_MAX_ADDRS: usize = 1024;

// D.6, E.1, E.2 limits
pub const HELLO_TIMEOUT_MS: u64 = 3_000;
pub const HELLO_FAIL_LIMIT: usize = 10;
pub const HELLO_FAIL_WINDOW_MS: u64 = 60_000;
pub const HELLO_BLOCK_MS: u64 = 300_000;
pub const REVOKED_CHECK_MS: u64 = 60_000;
pub const MAX_CONNECTIONS: usize = 16;
/// Of them, so that one permit cannot take every place (V05S-02).
pub const MAX_CONNECTIONS_PER_KEY: usize = 6;
pub const MAX_CONNECTIONS_NET: usize = 8;
/// Of them only for administrators, who bring the list of revoked permits.
pub const CONNECTIONS_FOR_ADMIN: usize = 2;
/// Connections of everybody that have not finished `hello`.
pub const MAX_WAITING: usize = 32;
pub const IDLE_TIMEOUT_MS: u64 = 10_000;
pub const KEEP_ALIVE_MS: u64 = 3_000;
pub const MAX_DATAGRAM: usize = 1200;
pub const DISCOVERY_REPLIES_PER_SEC: usize = 5;

// F.5, 2.6 logs and the live state
pub const DNS_OK_LOG_MS: i64 = 300_000;
pub const DNS_BLOCK_LOG_MS: i64 = 10_000;
pub const DNS_LOG_HOSTS: usize = 5_000;
/// Rows about sites within `PAGE_LOG_MS`; the rest is only counted.
pub const DNS_LOG_MAX: usize = 200;
pub const APP_LOG_MS: i64 = 5_000;
/// The same window is written again while somebody works: a report counts at most five minutes
/// for one row.
pub const APP_REPEAT_MS: i64 = 240_000;
pub const PAGE_LOG_MS: i64 = 30_000;
/// Different pages of one browser that are logged within `PAGE_LOG_MS`. The messages come from
/// the side of the student, so the log is protected from a flood.
pub const PAGE_LOG_MAX: usize = 200;
pub const PAGE_PATH_MAX: usize = 200;
pub const ACCESS_REQUEST_MS: i64 = 60_000;
/// Different hosts asked for within `ACCESS_REQUEST_MS`.
pub const ACCESS_REQUEST_MAX: usize = 30;
pub const APP_TITLE_MAX: usize = 120;
pub const ACTIVE_WINDOW_MS: u64 = 1_000;
pub const IDLE_AFTER_MS: u32 = 120_000;
pub const RECENT_HOSTS: usize = 20;
/// Open sites, and open programs, that a computer tells about.
pub const OPEN_MAX: usize = 20;
pub const STATUS_DEBOUNCE_MS: u64 = 250;
pub const STATUS_EVERY_MS: u64 = 5_000;
pub const MAX_EVENT_STREAMS: usize = 4;
pub const LOG_PULL_MAX: u32 = 5_000;
pub const LOG_PULL_NET_MAX: u32 = 500;

// D.8 serial rules
pub const REVOKED_FILE: &str = "revoked.json";
pub const REVOKED_DOC_MAX: usize = 2_000;
pub const REVOKED_SET_MAX: usize = 5_000;
pub const SERIAL_MAX: u64 = 9_007_199_254_740_991;
pub const SERIAL_JUMP_MAX: u64 = 1_000;
/// Students in one roster (F.7).
pub const ROSTER_MAX: usize = 2000;
pub const SERIAL_FIRST_MAX: u64 = 1_000_000;

// F.1, F.2 policy limits
pub const POLICY_MAX_RULES: usize = 5_000;
pub const LAYER_MAX_RULES: usize = 500;
pub const LAYER_MIN_MS: i64 = 60_000;
/// Templates of one teacher on one computer (E.5).
pub const TEMPLATES_PER_OWNER: usize = 50;
pub const MAX_UPSTREAMS: usize = 4;
pub const MAX_LAUNCHERS: usize = 50;
/// Always open: Windows uses them for the state of the connection, its updates, the clock and
/// the check of certificates (F.4). No host here may show other sites.
pub const SYSTEM_ALLOW: &[&str] = &[
    "msftconnecttest.com",
    "msftncsi.com",
    "windowsupdate.com",
    "update.microsoft.com",
    "windowsupdate.microsoft.com",
    "delivery.mp.microsoft.com",
    "definitionupdates.microsoft.com",
    "wdcp.microsoft.com",
    "smartscreen.microsoft.com",
    "time.windows.com",
    "crl.microsoft.com",
    "oneocsp.microsoft.com",
    "ocsp.digicert.com",
    "crl3.digicert.com",
    "crl4.digicert.com",
    "cacerts.digicert.com",
    "pki.goog",
    "lencr.org",
    "ocsp.globalsign.com",
    "crl.globalsign.com",
    "ocsp.sectigo.com",
    "crl.sectigo.com",
];
/// Search engines that cannot be made to filter by DNS; closed together with the safe search.
pub const SEARCH_UNSAFE: &[&str] = &[
    "html.duckduckgo.com",
    "lite.duckduckgo.com",
    "cn.bing.com",
    "search.yahoo.com",
    "search.yahoo.co.jp",
    "search.brave.com",
    "startpage.com",
    "ecosia.org",
    "go.mail.ru",
    "qwant.com",
    "mojeek.com",
    "search.aol.com",
    "ask.com",
    "presearch.com",
    "nova.rambler.ru",
    "dogpile.com",
    "metager.org",
    "searx.be",
];

// F.4 DNS answers
/// Lifetime of a block answer and the longest lifetime of any other answer, in seconds.
pub const DNS_BLOCK_TTL: u32 = 10;
pub const DNS_MAX_TTL: u32 = 60;
/// Firefox turns its own encrypted DNS off when this name does not exist.
pub const DNS_CANARY: &str = "use-application-dns.net";
/// Largest list file.
pub const LIST_MAX_BYTES: u64 = 64 << 20;
pub const LIST_EXTENSION: &str = "fst";
/// Names of the local network; they are resolved without the policy.
pub const DNS_LOCAL_SUFFIXES: &[&str] =
    &[".local", ".lan", ".home.arpa", ".in-addr.arpa", ".ip6.arpa"];

// B.6 cryptography
pub const PASSWORD_M_KIB: u32 = 65_536;
pub const PASSWORD_T: u32 = 3;
pub const PASSWORD_P: u32 = 1;
pub const PIN_M_KIB: u32 = 19_456;
pub const PIN_T: u32 = 2;
pub const PIN_P: u32 = 1;
/// Wrong PINs in a row before one student has to wait, and that time (7.3.3).
pub const PIN_TRIES: u32 = 5;
pub const PIN_LOCK_MS: i64 = 60_000;
/// Wrong PINs of all students together on one computer.
pub const PIN_TRIES_ALL: u32 = 10;
/// The longest wait after them; a pause of this length also forgets them.
pub const PIN_LOCK_MAX_MS: i64 = 600_000;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
pub const DOC_CONTEXT: &[u8] = b"linor-doc-v1";
/// Followed by the nonce of the question.
pub const AAD_PAIR: &[u8] = b"linor-pair-v1";
pub const AAD_ORG_KEY: &[u8] = b"linor-org-key-v1";
pub const AAD_BACKUP: &[u8] = b"linor-backup-v2";
pub const TEACHER_KEY_ENTROPY: &[u8] = b"linor-teacher-key-v1";
/// Where schools ask for help and tell about a hole in the program: an address or a page. Only the
/// owner of the program can give it (B-11); without it no release is made.
pub const SUPPORT_CONTACT: &str = "";
/// Public keys of update packages: the usual one, then the spare one that lies offline. A lost or
/// stolen key is replaced with a package signed by the other. Empty until the owner of the program
/// has made them (`docs/RELEASE.md`): then every package is refused.
pub const RELEASE_PKS: &[&str] = &[];

// F.8, 3.1, 3.2 updates
pub const UPDATE_PRODUCT: &str = "linor-student";
pub const UPDATE_EXTENSION: &str = "lnrpkg";
/// Oldest launcher that works with the programs of this version.
pub const MIN_LAUNCHER: &str = "0.1.0";
/// Limit of a package and of its unpacked files.
pub const UPDATE_MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Exit code of an agent that asks for an immediate restart.
pub const EXIT_RESTART: i32 = 75;
/// An agent that ends within this time after its start has failed early.
pub const EARLY_FAILURE_MS: u64 = 600_000;
/// A new version ends itself when it cannot open the network for this time. Shorter than
/// `EARLY_FAILURE_MS`, so that the launcher goes back to the previous version (V06C-05).
pub const NETWORK_TRIAL_MS: u64 = 300_000;
/// Key in `counters.json`: versions that the launcher has replaced by the previous one.
pub const COUNTER_BAD_VERSIONS: &str = "bad_versions";
pub const BAD_VERSIONS_MAX: usize = 10;

// B.8 languages
pub const LANGS: &[&str] = &["uz-Latn", "uz-Cyrl", "kaa", "ru"];
pub const DEFAULT_LANG: &str = "uz-Latn";

// 1.5.9 Keyboard Filter: names of the predefined combinations
/// Blocked at all times.
pub const KF_STATIC: &[&str] = &["Ctrl+Alt+Del", "Win+L"];
/// Blocked only while the screen is locked.
pub const KF_FOCUS: &[&str] = &[
    "Alt+Tab",
    "Alt+F4",
    "Ctrl+Esc",
    "Win+Tab",
    "Win+D",
    "Win+R",
    "Win+E",
    "Win+M",
    "Windows",
    "Shift+Ctrl+Esc",
    "Alt+Space",
];

// 2.4.11 policies that turn off the encrypted DNS of the browsers
pub const REG_CHROME: &str = r"SOFTWARE\Policies\Google\Chrome";
pub const REG_EDGE: &str = r"SOFTWARE\Policies\Microsoft\Edge";
pub const REG_FIREFOX: &str = r"SOFTWARE\Policies\Mozilla\Firefox";
pub const REG_FIREFOX_PROXY: &str = r"SOFTWARE\Policies\Mozilla\Firefox\Proxy";
/// Browsers made from Chromium that read its policies below their own key.
pub const REG_CHROMIUM: [&str; 4] = [
    r"SOFTWARE\Policies\Chromium",
    r"SOFTWARE\Policies\BraveSoftware\Brave",
    r"SOFTWARE\Policies\Vivaldi",
    r"SOFTWARE\Policies\YandexBrowser",
];
pub const REG_INTERNET_SETTINGS: &str =
    r"SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings";
pub const REG_FIREFOX_DOH: &str = r"SOFTWARE\Policies\Mozilla\Firefox\DNSOverHTTPS";

// 7.9.4 the history of the clipboard is off during an exam
pub const REG_WINDOWS_SYSTEM: &str = r"SOFTWARE\Policies\Microsoft\Windows\System";
pub const REG_CLIPBOARD_HISTORY: &str = "AllowClipboardHistory";
/// Value below `REG_KEY`: the setting before the exam.
pub const REG_CLIPBOARD_HISTORY_BEFORE: &str = "ClipboardHistoryBefore";
/// 0: Remote Desktop is on.
pub const REG_TERMINAL_SERVER: &str = r"SYSTEM\CurrentControlSet\Control\Terminal Server";
pub const REG_DENY_REMOTE: &str = "fDenyTSConnections";

// 1.5.13 policy value that removes "Lock" from Windows
pub const REG_POLICY_SYSTEM: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
/// The default value of each key is the path of the manifest of the native host.
pub const REG_NATIVE_HOSTS: [&str; 2] = [
    r"SOFTWARE\Google\Chrome\NativeMessagingHosts\uz.linor.guard",
    r"SOFTWARE\Microsoft\Edge\NativeMessagingHosts\uz.linor.guard",
];
pub const REG_DISABLE_LOCK: &str = "DisableLockWorkstation";

// 3.4–3.8 freezing
/// Folder of the students that survives a restart of a frozen computer.
pub const LINOR_DATA_DIR: &str = r"C:\LinorData";
/// Folders in it: one for every student, and the link to the folder of the present one (7.3.7).
pub const STUDENTS_DIR: &str = "Students";
pub const MY_DIR: &str = "Mening papkam";
/// Used while nobody has logged in (7.4.1).
pub const COMMON_DIR: &str = "Umumiy";
/// Works that wait for the teacher (7.4.5).
pub const SUBMIT_DIR: &str = "Topshiriq";
pub const SUBMIT_MAX_BYTES: u64 = 100 << 20;
/// One file of the teacher (7.4.3).
pub const FILE_MAX_BYTES: u64 = 200 << 20;
/// Files are refused when the disk has less free space.
pub const DISK_MIN_FREE: u64 = 2 << 30;
/// Limits of one collection from one computer (7.4.4).
pub const COLLECT_MAX_FILES: usize = 200;
/// Pieces of a collection on their way from the student UI to the agent.
pub const FILE_WINDOW: usize = 4;
pub const COLLECT_MAX_BYTES: u64 = 500 << 20;
/// Files of one computer that stayed there and are told by name; the rest is only counted.
pub const COLLECT_MAX_LEFT: usize = 20;
pub const LINOR_DATA_SDDL: &str =
    "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;;0x1200af;;;BU)(A;OICIIO;0x1301bf;;;BU)";
/// Freezing has been tried on a real computer (Stage 0.6, B-5). Until then the programs refuse to
/// freeze; a frozen computer can still be thawed.
pub const UWF_OK: bool = false;
/// Results of Stage 0.6, which has not been carried out yet: assumed values.
/// `none`, `bootstatuspolicy` or `bootstat_exclusion`.
pub const UWF_BOOT_FIX: &str = "none";
pub const UWF_REGISTRY_COMMIT: bool = true;
pub const BOOTSTAT_FILE: &str = r"C:\Windows\bootstat.dat";
pub const DEFENDER_DIRS: &[&str] = &[
    r"C:\Program Files\Windows Defender",
    r"C:\ProgramData\Microsoft\Windows Defender",
];
/// Registry that must survive a restart of a frozen computer. The paths of the services follow the
/// updates of Defender; the password of the computer in a domain changes every 30 days (V02C-10).
pub const FROZEN_KEYS: &[&str] = &[
    r"HKLM\SOFTWARE\Microsoft\Windows Defender",
    r"HKLM\SYSTEM\CurrentControlSet\Services\WdBoot",
    r"HKLM\SYSTEM\CurrentControlSet\Services\WdFilter",
    r"HKLM\SYSTEM\CurrentControlSet\Services\WdNisDrv",
    r"HKLM\SYSTEM\CurrentControlSet\Services\WdNisSvc",
    r"HKLM\SYSTEM\CurrentControlSet\Services\WinDefend",
    r"HKLM\SECURITY\Policy\Secrets\$MACHINE.ACC",
    r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation",
];
/// Exists only until the next start of Windows.
pub const REG_BOOT_KEY: &str = r"SOFTWARE\LinorBoot";
pub const DEFENDER_UPDATE_EXE: &str = r"C:\Program Files\Windows Defender\MpCmdRun.exe";
pub const DEFENDER_FIRST_MS: i64 = 600_000;
pub const DEFENDER_EVERY_MS: u64 = 86_400_000;
pub const REG_POWER: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Power";
pub const REG_HIBERBOOT: &str = "HiberbootEnabled";
/// Under `REG_KEY`: the value before the computer was prepared for freezing.
pub const REG_HIBERBOOT_BEFORE: &str = "HiberbootBefore";
pub const REG_WINDOWS_UPDATE: &str = r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU";
pub const REG_NO_AUTO_UPDATE: &str = "NoAutoUpdate";
pub const REG_STORE: &str = r"SOFTWARE\Policies\Microsoft\WindowsStore";
pub const REG_STORE_DOWNLOAD: &str = "AutoDownload";
pub const FROZEN_PROFILE_FILE: &str = "frozen_profile.json";
/// Keys in `counters.json`.
pub const COUNTER_THAW_BOOTS: &str = "thaw_boots_left";
pub const COUNTER_MAINT_STATE: &str = "maint_state";
pub const COUNTER_MAINT_STARTED: &str = "maint_started_ms";
pub const MAINT_IDLE: &str = "idle";
pub const MAINT_SERVICING: &str = "servicing";
/// File in `tmp`: the weekly task asks for the maintenance window.
pub const MAINT_REQUEST_FILE: &str = "maintenance.request";
pub const MAINT_LATE_MS: i64 = 6 * 3_600_000;
pub const THAW_BOOTS_MAX: u32 = 10;
/// A start time that differs by more is another start of Windows.
pub const FREEZE_REBOOT_S: u32 = 30;
pub const OVERLAY_REBOOT_S: u32 = 120;
/// Limits of the size that an administrator sets, MB. A small overlay is full in seconds.
pub const OVERLAY_MIN_MB: u32 = 1024;
pub const OVERLAY_MAX_MB: u32 = 65_536;
/// An overlay that is full so soon after the start will be full after the next one too.
pub const OVERLAY_EARLY_MS: i64 = 600_000;
/// Key in `counters.json`: starts in a row that ended so.
pub const COUNTER_OVERLAY_EARLY: &str = "overlay_early";
/// Upload frame: the other side writes it to its disk before it takes the next one.
pub const FRAME_WAIT_MS: u64 = 30_000;
pub const MAINT_REBOOT_S: u32 = 60;
pub const FREEZE_TICK_MS: u64 = 30_000;
pub const OVERLAY_CHECK_MS: u64 = 120_000;
pub const DISK_CHECK_MS: u64 = 300_000;
pub const DISK_LOW_MB: u64 = 5 * 1024;
pub const DISK_LOW_END_MB: u64 = 6 * 1024;

// Phase 10 programs of the student computers
/// Installers in `DATA_DIR`; only SYSTEM and the administrators can open the folder.
pub const SOFT_DIR: &str = "soft";
pub const SOFT_JOBS_FILE: &str = "soft_jobs.json";
/// Log of the last failed installation.
pub const SOFT_LOG_FILE: &str = "soft-install.log";
/// The waiting orders are looked at so often, also without a reason.
pub const SOFT_TICK_MS: u64 = 60_000;
/// Windows Installer is busy with something else: the next attempt.
pub const SOFT_RETRY_MS: u64 = 30_000;
/// One installer; three times as much space has to be free.
pub const SOFT_MAX_BYTES: u64 = 2 << 30;
/// An installer that needs longer waits for an answer in a window that nobody sees.
pub const SOFT_STEP_MS: u64 = 30 * 60_000;
/// Uninstallers go on after their first process has ended.
pub const SOFT_REMOVE_WAIT_MS: u64 = 5 * 60_000;
pub const SOFT_LIST_MAX: usize = 2_000;
/// A file that no order names is deleted after this time.
pub const SOFT_KEEP_MS: i64 = 24 * 3_600_000;
/// Orders that a computer tells about.
pub const SOFT_JOBS_MAX: usize = 50;
pub const SOFT_STEPS_MAX: usize = 20;
pub const SOFT_TARGETS_MAX: usize = 1_000;
pub const SOFT_ARGS_MAX: usize = 2_000;

// Phase 12: installers that students ask for
/// In the data directory: the file of the present request.
pub const INSTALLS_DIR: &str = "installs";
/// How long a request waits for the administrator.
pub const INSTALL_REQUEST_MS: u64 = 30 * 60_000;
pub const INSTALL_CODE_MS: u64 = 10 * 60_000;
/// Wrong codes that end a request.
pub const INSTALL_TRIES: u32 = 5;
/// Before the next request after a refusal.
pub const INSTALL_PAUSE_MS: u64 = 60_000;
/// Characters.
pub const INSTALL_REASON_MAX: usize = 200;

// The lock screen: it travels in the policy, so it must leave room in `MAX_JSON_FRAME`
pub const LOCK_PICTURE_MAX_BYTES: usize = 256 * 1024;
/// More would look like a desktop that can be used.
pub const LOCK_TRANSPARENCY_MAX: u8 = 80;

// Phase 11: restrictions of Windows
/// Values from before the first restriction, in `STATE_DIR`.
pub const WINDOWS_BEFORE_FILE: &str = "windows_before.json";
/// In the data directory; students may read it.
pub const PUBLIC_DIR: &str = "public";
/// What the teachers have set last, in `STATE_DIR`.
pub const WALLPAPER_FILE: &str = "wallpaper.json";
pub const WALLPAPER_MAX_BYTES: u32 = 5 << 20;
pub const WALLPAPER_MAX_SIDE: u32 = 3840;
/// How far ahead the clock of the teacher may be.
pub const WALLPAPER_AHEAD_MS: i64 = 5 * 60_000;
/// Students read the picture and change nothing.
pub const PUBLIC_SDDL: &str = "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";
/// The pages of the Settings application that stay open to students.
pub const SETTINGS_PAGES: [&str; 22] = [
    "display",
    "sound",
    "sound-devices",
    "apps-volume",
    "mousetouchpad",
    "devices-touchpad",
    "typing",
    "regionlanguage",
    "easeofaccess-display",
    "easeofaccess-visualeffects",
    "easeofaccess-mousepointer",
    "easeofaccess-cursor",
    "easeofaccess-magnifier",
    "easeofaccess-colorfilter",
    "easeofaccess-highcontrast",
    "easeofaccess-narrator",
    "easeofaccess-audio",
    "easeofaccess-closedcaptioning",
    "easeofaccess-speechrecognition",
    "easeofaccess-keyboard",
    "easeofaccess-mouse",
    "easeofaccess-eyecontrol",
];
