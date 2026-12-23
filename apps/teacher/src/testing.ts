// Sample data for the tests.
import type { AgentInfo, PcInfo, PolicyDraft, PolicyStatus, RoomSnapshot } from "./api";

export const pc = (over: Partial<PcInfo> = {}): PcInfo => ({
  agent_pk: "a1",
  pc_name: "PC-01",
  state: "active",
  online: true,
  connected: true,
  user: "Student",
  active: null,
  layer_error: null,
  partial: [],
  locked: false,
  agent_ver: "0.1.0",
  busy_owner: null,
  clock_bad: false,
  error: null,
  ...over,
});

export const snapshot = (over: Partial<RoomSnapshot> = {}): RoomSnapshot => ({
  room_id: "r1",
  lesson: null,
  pcs: [],
  layer: null,
  rights: { may_allow: "soft", may_allowlist: true },
  blocked: [],
  ...over,
});

export const agent = (over: Partial<AgentInfo> = {}): AgentInfo => ({
  agent_pk: "a1",
  room_id: "r1",
  pc_name: "DESKTOP-1",
  state: "pending",
  last_ip: "10.0.0.5",
  first_seen_ms: 0,
  agent_ver: "0.1.0",
  online: true,
  code: "ABCD-1234",
  code_duplicate: false,
  ...over,
});

export const draft = (guard: Partial<PolicyDraft["guard"]> = {}): PolicyDraft => ({
  lang: "uz-Latn",
  guard: {
    mode: "blocklist",
    block: [],
    hard: [],
    allow: [],
    safe_search: true,
    youtube: "off",
    upstream: [],
    fail_mode: "closed",
    categories: {},
    ...guard,
  },
  lesson: { may_allow: "soft", may_allowlist: true, may_open_categories: [], may_dev_mode: true },
  logs: { sites: true, apps: true, titles: true, retention_days: 30 },
  freeze: {
    overlay_type: "disk",
    overlay_mb: 0,
    warn_pct: 70,
    crit_pct: 90,
    maintenance: { enabled: false, weekday: 6, hour: 22 },
  },
  browser: { force_extension: true, incognito: false, devtools: false },
  apps: { applocker: "off", allow_paths: [], deny_exe: [], launchers: [] },
  login: { mode: "off", auto_logout_min: 0 },
});

export const policyStatus = (over: Partial<PolicyStatus> = {}): PolicyStatus => ({
  published_serial: 3,
  unpublished: false,
  foreign: null,
  serial_jump: false,
  has_org_key: true,
  pcs: [],
  ...over,
});
