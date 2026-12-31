// Sample data for the tests.
import type { AgentInfo, InstallAsk, Item, PcFreeze, PcInfo, PolicyDraft, PcUpdate, PolicyOptions, PolicyStatus, Program, Rights, RoomSnapshot, Row, SoftPc, SoftState, Status, UpdateStatus } from "./api";

export const status = (over: Partial<Status> = {}): Status => ({
  configured: true,
  joining: false,
  key_code: "0a1b2c3d",
  access: "owner",
  needs_password: false,
  permit_until_ms: null,
  revocations_stale: false,
  org_name: "Maktab",
  org_code: "ABCD-EF01",
  version: "0.8.0",
  contact: "",
  admin_unlocked: false,
  backup_stale: false,
  key_lost: false,
  unknown_room: false,
  db_damaged: false,
  former_permit: null,
  ...over,
});

export const pc = (over: Partial<PcInfo> = {}): PcInfo => ({
  agent_pk: "a1",
  pc_name: "PC-01",
  state: "active",
  online: true,
  connected: true,
  path: "lan",
  in_lesson: true,
  user: "Student",
  active: null,
  site: null,
  sites: [],
  behind: [],
  hears: false,
  watches: false,
  layer_error: null,
  partial: [],
  locked: false,
  muted: false,
  agent_ver: "0.1.0",
  busy_owner: null,
  clock_bad: false,
  error: null,
  frozen: false,
  overlay: "normal",
  disk_low: false,
  problems: [],
  picture_old: false,
  student: null,
  hand_ms: null,
  seat: null,
  ...over,
});

export const rights = (over: Partial<Rights> = {}): Rights => ({
  may_allow: "soft",
  may_allowlist: true,
  may_open_categories: [],
  may_dev_mode: true,
  applocker: false,
  ...over,
});

export const snapshot = (over: Partial<RoomSnapshot> = {}): RoomSnapshot => ({
  room_id: "r1",
  lesson: null,
  pcs: [],
  layer: null,
  rights: rights(),
  blocked: [],
  requests: [],
  programs: [],
  demo: null,
  audio: false,
  quiz: null,
  exam: null,
  kbps: 0,
  relay: null,
  ...over,
});

export const agent = (over: Partial<AgentInfo> = {}): AgentInfo => ({
  agent_pk: "a1",
  room_id: "r1",
  pc_name: "DESKTOP-1",
  state: "pending",
  last_ip: "10.0.0.5",
  first_seen_ms: 0,
  last_seen_ms: null,
  old_rules: false,
  agent_ver: "0.1.0",
  newer: false,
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
  windows: {
    wallpaper_locked: false,
    settings_limited: false,
    password_locked: false,
    store_off: false,
    installs_locked: false,
  },
  lock: { color: "#FFC21A", transparency: 0, picture: "" },
});

export const policyOptions = (over: Partial<PolicyOptions> = {}): PolicyOptions => ({
  lists: [{ name: "games", builtin: true, domains: 40 }],
  extension_ready: false,
  applocker_ok: false,
  freeze_ok: true,
  ...over,
});

export const policyStatus = (over: Partial<PolicyStatus> = {}): PolicyStatus => ({
  published_serial: 3,
  published_ms: null,
  changes: 0,
  unpublished: false,
  foreign: null,
  foreign_ms: null,
  foreign_revoked: false,
  can_accept: false,
  serial_jump: false,
  has_org_key: true,
  pcs: [],
  ...over,
});

export const pcUpdate = (over: Partial<PcUpdate> = {}): PcUpdate => ({
  agent_pk: "a1",
  room_id: "r1",
  pc_name: "PC-01",
  version: "0.2.0",
  online: true,
  state: "outdated",
  percent: 0,
  error: null,
  last_seen_ms: null,
  ...over,
});

export const updateStatus = (over: Partial<UpdateStatus> = {}): UpdateStatus => ({
  package: {
    product: "linor-student",
    version: "0.3.1",
    created_ms: 0,
    min_launcher: "0.1.0",
    files: [{ name: "linor-agent.exe", size: 12_582_912, sha256: "00" }],
  },
  auto: false,
  rolled_back: false,
  tested: false,
  proving: null,
  size: 12_582_912,
  pcs: [pcUpdate()],
  ...over,
});

export const pcFreeze = (
  over: Partial<PcFreeze> = {},
  data: Partial<NonNullable<PcFreeze["data"]>> = {},
): PcFreeze => ({
  agent_pk: "a1",
  pc_name: "PC-01",
  online: true,
  data: {
    current: "frozen",
    next: "frozen",
    thaw_boots_left: 0,
    overlay: { type: "disk", max_mb: 8192, used_mb: 2048 },
    disk_free_mb: 51_200,
    ...data,
  },
  error: null,
  first: false,
  ...over,
});

export const item = (over: Partial<Item> = {}): Item => ({
  item_id: "i1",
  name: "Blender",
  version: "5.0.1",
  publisher: "Blender Foundation",
  winget_id: null,
  sha256: "00",
  size: 3 << 20,
  ext: "msi",
  kind: "msi",
  args: "",
  ok_codes: [],
  signer: "Blender Foundation",
  needs: [],
  tested: true,
  added_ms: 1,
  ...over,
});

export const orderRow = (over: Partial<Row> = {}): Row => ({
  order_id: "o1",
  agent_pk: "a1",
  action: "install",
  item_id: "i1",
  name: "Blender",
  version: "5.0.1",
  steps: [],
  state: "done",
  code: null,
  exit: null,
  percent: 0,
  created_ms: 0,
  changed_ms: 0,
  ...over,
});

export const softState = (over: Partial<SoftState> = {}): SoftState => ({
  owner: true,
  recovery: true,
  items: [item()],
  rows: [],
  fetches: [],
  checking: false,
  ...over,
});

export const softPc = (n: number, over: Partial<SoftPc> = {}): SoftPc => ({
  agent_pk: `a${n}`,
  room_id: "r1",
  pc_name: `PC-0${n}`,
  online: true,
  known: true,
  truncated: false,
  error: null,
  ...over,
});

/** `on`: numbers of the computers. */
export const program = (on: number[], over: Partial<Program> = {}): Program => ({
  name: "Blender",
  publisher: "Blender Foundation",
  winget_id: null,
  latest: null,
  item_id: null,
  protected: false,
  on: on.map((n) => ({ agent_pk: `a${n}`, version: "5.0.1", scope: "machine", removal: "msi", old: null })),
  ...over,
});

export const installAsk = (over: Partial<InstallAsk> = {}): InstallAsk => ({
  agent_pk: "a1",
  room_id: "r1",
  pc_name: "PC-07",
  request_id: "q1",
  file: "Scratch.exe",
  size: 3 << 20,
  sha256: "ab",
  ext: "exe",
  kind: "nsis",
  name: null,
  version: null,
  publisher: null,
  signer: "Scratch Foundation",
  args: "/S",
  student: "Madina Alieva",
  left_s: 700,
  code: null,
  ...over,
});
