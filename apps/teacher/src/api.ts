// The only place that talks to the backend.
import type {
  ActiveApp,
  BasePolicy,
  DemoMode,
  FreezeGetData,
  FreezeSetArgs,
  InputEvent,
  InputMode,
  Layer,
  LayerMode,
  LockSetArgs,
  MayAllow,
  PowerAction,
  StudentRef,
  TemplateInfo,
  UpdateManifest,
} from "@linor/proto";
import { toBytes, type TileBuffer } from "@linor/ui-kit";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";

export type { DemoMode, FreezeSetArgs };

export interface AppError {
  code: string;
  params: Record<string, unknown>;
}

export interface Status {
  configured: boolean;
  /** The request for a permit was written; the permit is awaited. */
  joining: boolean;
  /** Long code of the key of this application. */
  key_code: string;
  /** What this application may do in the administration section. */
  access: "owner" | "deputy" | "none";
  /** A deputy administrator has to choose a password first. */
  needs_password: boolean;
  permit_until_ms: number | null;
  /** The list of revoked permits has to be signed again. */
  revocations_stale: boolean;
  org_name: string | null;
  /** The installer of the students shows the same code. */
  org_code: string | null;
  version: string;
  /** Empty until the owner of the program gives it. */
  contact: string;
  admin_unlocked: boolean;
  backup_stale: boolean;
  /** The computers refuse this application until it gets a new permit. */
  key_lost: boolean;
  /** The permit is for all rooms, and there is one that the application does not know. */
  unknown_room: boolean;
  /** The database is damaged: some rows may not be written. */
  db_damaged: boolean;
  /** Permit of the computer whose backup was restored, until somebody decides about it. */
  former_permit: string | null;
}

export interface Room {
  room_id: string;
  name: string;
  active: number;
  /** Classes that learn here; none: all of them. */
  classes: string[];
  /** Computers that answer here; null: none does, but they may be there over the internet. */
  online: number | null;
  /** The teacher who has the room now. */
  busy: string | null;
}

export interface Settings {
  lang: string;
  my_name: string;
  /** Limit of the demonstration in Mbit/s; null is the usual one. */
  demo_mbps: number | null;
  /** The same for all pictures over the internet. */
  net_mbps: number | null;
}

export interface LessonInfo {
  lesson_id: string;
  mine: boolean;
  owner_name: string | null;
  started_ms: number | null;
  /** Chosen at the start of the lesson. */
  class: string | null;
  /**
   * It was interrupted at that time, with so many screens locked; nothing is sent until the
   * teacher says whether it goes on.
   */
  asks: { at_ms: number; locked: number } | null;
}

/** Part of the lesson rules that the policy of the room does not let through. */
export type LayerPart = "mode" | "allow" | "open_categories" | "dev_mode";

export interface PcInfo {
  agent_pk: string;
  pc_name: string;
  state: string;
  online: boolean;
  connected: boolean;
  /** Network of the connection. */
  path: "lan" | "net" | null;
  /** In the lesson of this application. */
  in_lesson: boolean;
  user: string | null;
  active: ActiveApp | null;
  /** The site in the browser in front, and every open one. */
  site: string | null;
  sites: string[];
  /** Programs with an open window that are not in front. */
  behind: string[];
  /** The student hears the teacher. */
  hears: boolean;
  /** The student sees the screen of the teacher. */
  watches: boolean;
  layer_error: string | null;
  partial: LayerPart[];
  locked: boolean;
  muted: boolean;
  agent_ver: string | null;
  busy_owner: string | null;
  clock_bad: boolean;
  error: string | null;
  frozen: boolean;
  /** Use of the overlay. */
  overlay: "normal" | "warning" | "critical";
  disk_low: boolean;
  /** Codes of what does not work there (`problem.<code>`). */
  problems: (
    | "lock"
    | "helper"
    | "ui"
    | "dns_closed"
    | "dns_adapter"
    | "db"
    | "proxy_open"
    | "extension"
    | "desktop"
    | "window"
    | "clipboard"
    | "no_student"
  )[];
  /** No news of the screen for some time. */
  picture_old: boolean;
  /** The student who works there. */
  student: StudentRef | null;
  /** The student calls the teacher since then. */
  hand_ms: number | null;
  /** Place in the layout of the room, pixels. */
  seat: [number, number] | null;
}

export interface LayerInfo {
  layer: Layer;
  template_id: string | null;
}

export interface Rights {
  may_allow: MayAllow;
  may_allowlist: boolean;
  /** Categories that are blocked now and may be opened. */
  may_open_categories: string[];
  may_dev_mode: boolean;
  /** AppLocker restricts the programs of the room. */
  applocker: boolean;
}

/** A student asks to open a site. */
export interface RequestInfo {
  agent_pk: string;
  ts_ms: number;
  pc_name: string;
  host: string;
  /** The rule that a lesson cannot lift. */
  hard: string | null;
}

export interface BlockedInfo {
  ts_ms: number;
  pc_name: string;
  host: string;
  rule: string;
}

export interface RoomSnapshot {
  room_id: string;
  lesson: LessonInfo | null;
  pcs: PcInfo[];
  layer: LayerInfo | null;
  /** Null until a policy is published for the room. */
  rights: Rights | null;
  blocked: BlockedInfo[];
  requests: RequestInfo[];
  /** Programs in use now that a lesson may block. */
  programs: string[];
  demo: DemoInfo | null;
  /** The students hear the teacher. */
  audio: boolean;
  /** The question or the test, also when it is over. */
  quiz: QuizInfo | null;
  /** The exam, also when it is over. */
  exam: ExamInfo | null;
  /** Speed of all pictures. */
  kbps: number;
  /** The relay of the room answers; null while the internet is off here. */
  relay: boolean | null;
}

export interface DemoInfo {
  mode: DemoMode;
  /** Computers that get the pictures now, and all wanted ones. */
  shown: number;
  targets: number;
  level: number;
  kbps: number;
}

export type Preset = "economy" | "fast" | "sharp";

export interface InternetInfo {
  relay_url: string;
  rooms: {
    room_id: string;
    name: string;
    on: boolean;
    total: number;
    /** Computers that have the newest document of the room. */
    synced: number;
  }[];
}

export type LayerList = "allow" | "block";
export type LayerChange =
  | { t: "add"; list: LayerList; text: string }
  | { t: "remove"; list: LayerList; rule: string }
  | { t: "mode"; mode: LayerMode }
  | { t: "category"; name: string; open: boolean }
  | { t: "exe"; name: string; block: boolean }
  | { t: "allow_exe"; name: string; allow: boolean }
  | { t: "only_exe"; on: boolean }
  /** Every site is closed; the list of the allowed ones becomes empty. */
  | { t: "shut" }
  | { t: "dev_mode"; on: boolean };

export type EventGroup = "sites" | "blocks" | "apps" | "system";

export interface LogFilter {
  room_id: string;
  agent_pk: string | null;
  from_ms: number | null;
  to_ms: number | null;
  group: EventGroup | null;
  host: string;
  offset: number;
  max_id: number | null;
}

export interface JournalRow {
  id: number;
  ts_ms: number;
  pc_name: string;
  kind: string;
  host: string | null;
  detail: string | null;
  student: string | null;
}

export interface JournalPage {
  rows: JournalRow[];
  more: boolean;
  pcs: { agent_pk: string; pc_name: string }[];
  /** For the next pages: rows that came after the first one do not move them. */
  max_id: number;
}

export interface ReportFilter {
  room_id: string;
  agent_pk: string | null;
  from_ms: number | null;
  to_ms: number | null;
}

export interface SiteRow {
  site: string;
  count: number;
}

export interface Reports {
  top_sites: { pages: boolean; rows: SiteRow[] };
  blocked: { host: string; pc_name: string; count: number }[];
  apps: { exe: string; ms: number }[];
  lessons: {
    lesson_id: string;
    started_ms: number;
    ended_ms: number | null;
    pcs: number;
    sites: SiteRow[];
    blocked: number;
  }[];
  applocker: { exe: string; pcs: number; count: number; last_ms: number }[];
}

export interface AgentInfo {
  agent_pk: string;
  room_id: string;
  pc_name: string;
  state: "pending" | "active" | "ignored";
  last_ip: string | null;
  first_seen_ms: number | null;
  agent_ver: string | null;
  /** The computer runs a later version than this application. */
  newer: boolean;
  online: boolean;
  code: string;
  code_duplicate: boolean;
}

/** What an administrator edits: the policy without serial, room and time. */
export type PolicyDraft = Omit<BasePolicy, "serial" | "room_id" | "issued_ms" | "format">;

export type RuleList = "hard" | "block" | "allow";

/** Domains under one name. */
export interface ListInfo {
  name: string;
  builtin: boolean;
  domains: number;
}

export interface ImportedList {
  name: string;
  domains: number;
  bad: number;
}

/** What the sheet of the policy needs besides the draft. */
export interface PolicyOptions {
  lists: ListInfo[];
  /** Both stores have the browser extension. */
  extension_ready: boolean;
  /** The computers apply AppLocker. */
  applocker_ok: boolean;
  /** Freezing has been tried on real computers. */
  freeze_ok: boolean;
}

export interface Imported {
  rules: string[];
  duplicates: number;
  bad: number;
}

export interface PcPolicyInfo {
  agent_pk: string;
  pc_name: string;
  state: "none" | "current" | "queued" | "offline" | "refused";
  serial: number;
  error: string | null;
  /** Category lists that the computer does not have yet. */
  lists: string[];
  lists_error: string | null;
}

export interface PolicyStatus {
  published_serial: number;
  unpublished: boolean;
  foreign: string | null;
  /** That administrator has lost the permit. */
  foreign_revoked: boolean;
  serial_jump: boolean;
  has_org_key: boolean;
  pcs: PcPolicyInfo[];
}

export type PcUpdateState =
  | "unknown"
  | "current"
  | "outdated"
  | "sending"
  | "waiting"
  | "offline"
  | "rolled_back"
  | "error";

export interface PcUpdate {
  agent_pk: string;
  room_id: string;
  pc_name: string;
  version: string | null;
  online: boolean;
  state: PcUpdateState;
  percent: number;
  error: string | null;
}

export interface UpdateStatus {
  package: UpdateManifest | null;
  auto: boolean;
  /** A computer took the package back: it is broken. */
  rolled_back: boolean;
  /** The package may go to all computers. */
  tested: boolean;
  pcs: PcUpdate[];
}

export interface PcFreeze {
  agent_pk: string;
  pc_name: string;
  online: boolean;
  data: FreezeGetData | null;
  error: string | null;
  /** Not frozen yet: the checklist comes first. */
  first: boolean;
}

export type Targets = "all" | string[];

export interface ActionResult {
  agent_pk: string;
  error: string | null;
}

/** Commands reject with `AppError`; anything else is a failure of the bridge itself. */
export function toAppError(e: unknown): AppError {
  if (typeof e === "object" && e !== null && "code" in e && typeof e.code === "string") {
    return { code: e.code, params: "params" in e ? (e.params as AppError["params"]) : {} };
  }
  console.error(e);
  return { code: "internal", params: {} };
}

export const appStatus = () => invoke<Status>("app_status");
export const orgCreate = (orgName: string, myName: string, password: string) =>
  invoke<void>("org_create", { orgName, myName, password });
/** Returns the permit of the computer that made the backup. */
export const orgRestore = (path: string, password: string, myName: string) =>
  invoke<string | null>("org_restore", { path, password, myName });
export const backupExport = (path: string) => invoke<void>("backup_export", { path });

/** `left`: computers that still obey the key before the current one. */
export interface OrgKeyInfo {
  recovery: boolean;
  left: string[];
}
export const orgKeyInfo = () => invoke<OrgKeyInfo>("org_key_info");
export const recoveryCreate = (path: string, password: string) =>
  invoke<void>("recovery_create", { path, password });
export const orgRotate = (path: string, recoveryPassword: string, password: string) =>
  invoke<void>("org_rotate", { path, recoveryPassword, password });

export const adminUnlock = (password: string) => invoke<void>("admin_unlock", { password });
export const adminLock = () => invoke<void>("admin_lock");
export const adminChangePassword = (old: string, password: string) =>
  invoke<void>("admin_change_password", { old, new: password });
export const adminSetPassword = (password: string) => invoke<void>("admin_set_password", { password });

/** What the administrator compares with the new teacher. */
export interface Candidate {
  teacher_pk: string;
  admin_pk: string | null;
  name: string;
  code: string;
  /** There is a permit in force: the new one takes its place. */
  known: boolean;
}

export interface IssueArgs {
  teacher_pk: string;
  admin_pk: string | null;
  name: string;
  /** null: every room. */
  rooms: string[] | null;
  /** Also a deputy administrator. */
  admin: boolean;
  /** Works also over the internet. */
  net: boolean;
  not_before_ms: number;
  not_after_ms: number;
}

/** The newest permit of a teacher. */
export interface PermitInfo {
  serial: string;
  name: string;
  code: string;
  admin: boolean;
  /** Names; null: every room. */
  rooms: string[] | null;
  net: boolean;
  not_before_ms: number;
  not_after_ms: number;
  state: "active" | "future" | "expired" | "revoked";
  mine: boolean;
}

export const permitAsk = (name: string, path: string) => invoke<void>("permit_ask", { name, path });
export const permitJoin = (path: string) => invoke<void>("permit_join", { path });
export const permitRenew = (path: string) => invoke<void>("permit_renew", { path });
export const permitCandidate = (path: string) => invoke<Candidate>("permit_candidate", { path });
export const permitIssue = (args: IssueArgs, path: string) => invoke<void>("permit_issue", { args, path });
export const permitExtend = (serial: string, path: string) => invoke<void>("permit_extend", { serial, path });
export const permitList = () => invoke<PermitInfo[]>("permit_list");
/** Revokes every permit of this teacher. */
export const permitRevoke = (serial: string) => invoke<void>("permit_revoke", { serial });
export const formerKeep = () => invoke<void>("former_keep");
export const permitRenewMine = () => invoke<void>("permit_renew_mine");
export const revocationsReissue = () => invoke<void>("revocations_reissue");
/** Names of the computers without the newest list of revoked permits. */
export const revocationsWaiting = () => invoke<string[]>("revocations_waiting");
export const roomList = () => invoke<Room[]>("room_list");
export const roomCreate = (name: string) => invoke<string>("room_create", { name });
export const roomRename = (roomId: string, name: string) =>
  invoke<void>("room_rename", { roomId, name });
export const roomClasses = (roomId: string, classes: string[]) =>
  invoke<void>("room_classes", { roomId, classes });
export const roomDelete = (roomId: string) => invoke<void>("room_delete", { roomId });
export const roomExport = (roomId: string, path: string) =>
  invoke<void>("room_export", { roomId, path });
export const settingsGet = () => invoke<Settings>("settings_get");
export const settingsSet = ({ lang, my_name, demo_mbps, net_mbps }: Settings) =>
  invoke<void>("settings_set", {
    lang,
    myName: my_name,
    demoMbps: demo_mbps,
    netMbps: net_mbps,
  });

export const internetInfo = () => invoke<InternetInfo>("internet_info");
export const internetCheck = (url: string) => invoke<void>("internet_check", { url });
export const internetSave = (url: string) => invoke<void>("internet_save", { url });
export const internetSet = (roomId: string, on: boolean) =>
  invoke<void>("internet_set", { roomId, on });

export const pcSeatSet = (agentPk: string, seat: [number, number]) =>
  invoke<void>("pc_seat_set", { agentPk, seat });

export interface Pupil {
  student_id: string;
  name: string;
  class: string;
}

/** Class, then `agent_pk`, then `student_id`. */
export type Seats = Record<string, Record<string, string>>;

export interface Seating {
  students: Pupil[];
  seats: Seats;
  /** The class of the last lesson in the room. */
  last_class: string | null;
  /** The students come by their seats, so a class must be chosen. */
  by_seats: boolean;
}

export const studentAssign = (agentPk: string, studentId: string) =>
  invoke<ActionResult[]>("student_assign", { agentPk, studentId });
export const studentLogout = (targets: Targets) => invoke<ActionResult[]>("student_logout", { targets });
/** A program of the policy that a teacher may start. */
export interface LauncherInfo {
  id: string;
  name: string;
  /** Its file in small letters. */
  exe: string;
}

/** `correct`: number of the right option, from 0. */
export interface Question {
  text: string;
  options: string[];
  correct: number | null;
  duration_s: number;
}

/** A single question is a test without a title. */
export interface Quiz {
  title: string;
  questions: Question[];
}

export interface QuizFile {
  name: string;
  title: string;
  count: number;
}

/** The present question of a test, or the last one when the test is over. */
export interface QuizInfo {
  title: string;
  at: number;
  count: number;
  question: Question;
  ends_ms: number;
  running: boolean;
  /** Computers that show the question. */
  sent: number;
  /** No computer has the question: the test waits for them. */
  waiting: boolean;
  /** By the key of the computer. */
  answers: Partial<Record<string, number>>;
}

export interface QuizResults {
  title: string;
  questions: Question[];
  rows: { name: string; class: string; answers: (number | null)[]; score: number }[];
}

/** A test that has been held; its results are stored. */
export interface PastQuiz {
  run_id: string;
  title: string;
  started_ms: number;
}

export const quizStart = (targets: Targets, quiz: Quiz) => invoke<ActionResult[]>("quiz_start", { targets, quiz });
/** `at`: the question that is on the screen. */
export const quizNext = (at: number) => invoke<void>("quiz_next", { at });
export const quizStop = () => invoke<void>("quiz_stop");
/** Makes room for another test; the results stay in the list of the past ones. */
export const quizClose = () => invoke<void>("quiz_close");
/** Newest first. */
export const quizPast = () => invoke<PastQuiz[]>("quiz_past");
export const quizDelete = (runId: string) => invoke<void>("quiz_delete", { runId });
/** Without a number: of the test on the room page. */
export const quizResults = (runId: string | null) => invoke<QuizResults>("quiz_results", { runId });
export const quizExport = (runId: string | null, path: string) => invoke<void>("quiz_export", { runId, path });
export const quizList = () => invoke<QuizFile[]>("quiz_list");
export const quizLoad = (name: string) => invoke<Quiz>("quiz_load", { name });
/** Returns the new name of the file. */
export const quizSave = (name: string | null, quiz: Quiz) => invoke<string>("quiz_save", { name, quiz });

/** Rules of an exam; `apps` are the programs that are no violation. */
export interface Exam {
  allow: string[];
  apps: string[];
  block_exe: string[];
  minutes: number;
  mute: boolean;
}

export interface ExamTemplate {
  template_id: string;
  name: string;
  allow: string[];
  block_exe: string[];
  minutes: number;
  apps: string[];
  mute: boolean;
}

/** A computer that was not watched for a time. */
export interface ExamGap {
  agent_pk: string;
  name: string;
  from_ms: number;
  /** `null` while it lasts. */
  to_ms: number | null;
}

export interface ExamInfo {
  started_ms: number;
  ends_ms: number;
  ended_ms: number | null;
  /** Only the lesson has ended: the computers keep the rules until `ends_ms`. */
  kept: boolean;
  /** Computers with a forbidden program in front. */
  wrong: string[];
  /** All violations; the list has only the newest ones. */
  count: number;
  violations: { ts_ms: number; agent_pk: string | null; name: string; exe: string; title: string }[];
  /** Newest first. */
  gaps: ExamGap[];
}

export const requestRefuse = (agentPk: string, host: string) => invoke<void>("request_refuse", { agentPk, host });

export const examStart = (exam: Exam) => invoke<ActionResult[]>("exam_start", { exam });
export const examEnd = () => invoke<ActionResult[]>("exam_end");
export const examExtend = (minutes: number) => invoke<ActionResult[]>("exam_extend", { minutes });
export const examClose = () => invoke<void>("exam_close");
export const examExport = (path: string) =>
  invoke<void>("exam_export", { tzOffsetMin: -new Date().getTimezoneOffset(), path });
export const examSaved = () => invoke<ExamTemplate[]>("exam_saved");
export const examSave = (name: string, exam: Exam) => invoke<string>("exam_save", { name, exam });

export const siteOpen = (targets: Targets, url: string) => invoke<ActionResult[]>("site_open", { targets, url });
export const launchersGet = (roomId: string) => invoke<LauncherInfo[]>("launchers_get", { roomId });
export const appRun = (targets: Targets, launcherId: string) =>
  invoke<ActionResult[]>("app_run", { targets, launcherId });
export const appClose = (targets: Targets, exe: string) => invoke<ActionResult[]>("app_close", { targets, exe });
export const soundMute = (targets: Targets, on: boolean) => invoke<ActionResult[]>("sound_mute", { targets, on });

/** A transfer with one computer. */
export interface PcFiles {
  agent_pk: string;
  done: boolean;
  /** The files counted before it are there all the same. */
  error: string | null;
  files: number;
  skipped: number;
  /** Collected without the mark that makes Windows warn. */
  unmarked: number;
}

/** The present transfer or the last one of the lesson. */
export interface Transfer {
  collect: boolean;
  running: boolean;
  /** Bytes for one computer; 0: not known. */
  size: number;
  /** Bytes of all computers together. */
  bytes: number;
  dir: string | null;
  doubled: string[];
  pcs: PcFiles[];
}

export const chooseFiles = () => open({ multiple: true });
export const filesPush = (targets: Targets, paths: string[], folder: string) =>
  invoke<Transfer>("files_push", { targets, paths, folder });
export const filesCollect = (targets: Targets, folder: string, date: string, time: string) =>
  invoke<Transfer>("files_collect", { targets, folder, date, time });
export const filesStatus = () => invoke<Transfer>("files_status");
/** The computers keep what they have already. */
export const filesCancel = () => invoke<void>("files_cancel");
export const filesOpen = (dir: string) => invoke<void>("files_open", { dir });
export const seatsGet = (roomId: string) => invoke<Seating>("seats_get", { roomId });
export const seatsSet = (roomId: string, seats: Seats) => invoke<void>("seats_set", { roomId, seats });

export interface StudentInfo {
  student_id: string;
  name: string;
  class: string;
  has_pin: boolean;
  active: boolean;
}

export const studentsList = () => invoke<StudentInfo[]>("students_list");
export const studentAdd = (name: string, cls: string) =>
  invoke<string>("student_add", { name, class: cls });
export const studentEdit = (studentId: string, name: string, cls: string) =>
  invoke<void>("student_edit", { studentId, name, class: cls });
export const studentSetActive = (studentId: string, active: boolean) =>
  invoke<void>("student_set_active", { studentId, active });

export const studentDelete = (studentId: string) => invoke<void>("student_delete", { studentId });
export const classMove = (from: string, to: string) => invoke<void>("class_move", { from, to });

export interface ImportResult {
  added: number;
  /** Class and name. */
  duplicates: string[];
  inactive: { student_id: string; name: string }[];
  errors: number;
  /** The first of them. */
  error_lines: number[];
}

/** What a person did in this application. */
export interface AuditRow {
  id: number;
  ts_ms: number;
  action: string;
  target: string | null;
  /** JSON or a name. */
  detail: string | null;
}
/** 200 rows before the row `before`, newest first. */
export const auditList = (before: number | null) => invoke<AuditRow[]>("audit_list", { before });

export interface PinCard {
  name: string;
  class: string;
  pin: string;
}

export const studentsMakePins = (ids: string[]) => invoke<PinCard[]>("students_make_pins", { ids });
export interface RosterInfo {
  serial: number;
  stale: boolean;
  /** The students or their seats changed after the publication. */
  unpublished: boolean;
  total: number;
  synced: number;
  refused: { pc_name: string; code: string }[];
}

export const rosterPublish = () => invoke<number>("roster_publish");
export const rosterInfo = () => invoke<RosterInfo>("roster_info");
/** Without `write` only tells what would happen. */
export const studentsImport = (path: string, write: boolean) =>
  invoke<ImportResult>("students_import", { path, write });

export const roomSelect = (roomId: string | null) => invoke<void>("room_select", { roomId });
export const roomState = () => invoke<RoomSnapshot | null>("room_state");
/** Computers in the lesson of another teacher: `force` takes them, only for administrators. */
export type Busy = "refuse" | "skip" | "force";
export const lessonStart = (roomId: string, cls: string | null, busy: Busy) =>
  invoke<void>("lesson_start", { roomId, class: cls, busy });
/** Returns the computers that are here and have not confirmed the end. */
export const lessonEnd = () => invoke<string[]>("lesson_end");
export const lessonGoOn = () => invoke<void>("lesson_go_on");
export const lockSet = (targets: Targets, { on, text }: LockSetArgs) =>
  invoke<ActionResult[]>("lock_set", { targets, on, text });
export const msgSend = (targets: Targets, text: string, durationS: number) =>
  invoke<ActionResult[]>("msg_send", { targets, text, durationS });
export const powerSend = (targets: Targets, action: PowerAction, delayS: number) =>
  invoke<ActionResult[]>("power_send", { targets, action, delayS });
export const appQuit = () => invoke<void>("app_quit");

/** 32 bytes of the key and the JPEG, or both as text when `channel_mode` is `base64`. */
type PictureMessage = ArrayBuffer | { agent_pk: string; jpeg_b64: string };
const PK_BYTES = 32;

/** Small pictures; an empty one removes the last picture. The newest caller gets them. */
export const thumbsOpen = (put: (agentPk: string, jpeg: Uint8Array<ArrayBuffer>) => void) => {
  const channel = new Channel<PictureMessage>((message) => {
    if (!(message instanceof ArrayBuffer)) return put(message.agent_pk, toBytes(message.jpeg_b64));
    const bytes = new Uint8Array(message);
    const hex = Array.from(bytes.subarray(0, PK_BYTES), (b) => b.toString(16).padStart(2, "0"));
    put(hex.join(""), bytes.subarray(PK_BYTES));
  });
  return invoke<void>("thumbs_open", { channel });
};
/** Computers whose cards are on the screen now. */
export const thumbsVisible = (agentPks: string[]) => invoke<void>("thumbs_visible", { agentPks });
/** `control`: with the mouse and the keyboard of the computer. */
export const viewWindow = (agentPk: string, control = false) => invoke<void>("view_window", { agentPk, control });
/** Resolves when the stream is open. `onEnd` gets an error code. */
export const viewOpen = (
  agentPk: string,
  preset: Preset,
  push: (buffer: TileBuffer) => void,
  onEnd: (code: string) => void,
) =>
  invoke<void>("view_open", {
    agentPk,
    preset,
    channel: new Channel(push),
    ended: new Channel(onEnd),
  });
export const viewRefresh = (agentPk: string) => invoke<void>("view_refresh", { agentPk });
/** Control of a student's computer. Resolves when it has begun; `onEnd`: it stopped by itself. */
export const inputStart = (agentPk: string, mode: InputMode, onEnd: () => void) =>
  invoke<void>("input_start", { agentPk, mode, ended: new Channel(onEnd) });
export const inputStop = (agentPk: string) => invoke<void>("input_stop", { agentPk });

/** Sends the events one after another: two calls at once could change places. */
export function inputSender(agentPk: string): (event: InputEvent) => void {
  let waiting: InputEvent[] = [];
  let busy = false;
  const flush = async () => {
    if (busy) return;
    busy = true;
    while (waiting.length > 0) {
      const events = waiting;
      waiting = [];
      // `onEnd` tells about the end of the control.
      await invoke("input_send", { agentPk, events }).catch(() => undefined);
    }
    busy = false;
  };
  return (event) => {
    waiting.push(event);
    void flush();
  };
}

export const demoStart = (targets: Targets, mode: DemoMode) =>
  invoke<ActionResult[]>("demo_start", { targets, mode });
export const demoStop = () => invoke<void>("demo_stop");
/** The voice of the teacher; only `mic.ts` calls these. */
export const audioStart = (targets: Targets) => invoke<void>("audio_start", { targets });
export const audioPacket = (packet: Uint8Array) => invoke<void>("audio_packet", packet);
export const audioStop = () => invoke<void>("audio_stop");

/** Computer whose screen this window shows; undefined in the main window. */
export const viewedPc = (): string | undefined =>
  /^view-(.+)$/.exec(getCurrentWindow().label)?.[1];

export const agentList = () => invoke<AgentInfo[]>("agent_list");
export const agentApprove = (agentPk: string, pcName: string, codeTail: string | null) =>
  invoke<void>("agent_approve", { agentPk, pcName, codeTail });
export const agentApproveAll = (roomId: string, agentPks: string[], prefix: string) =>
  invoke<ActionResult[]>("agent_approve_all", { roomId, agentPks, prefix });
export const agentReject = (agentPk: string) => invoke<void>("agent_reject", { agentPk });
export const agentRestore = (agentPk: string) => invoke<void>("agent_restore", { agentPk });
export const agentRename = (agentPk: string, pcName: string) =>
  invoke<void>("agent_rename", { agentPk, pcName });
/** `false`: the computer was not reached and still keeps its room. */
export const agentRemove = (agentPk: string) => invoke<boolean>("agent_remove", { agentPk });
export const scanRangesGet = (roomId: string) => invoke<string[]>("scan_ranges_get", { roomId });
export const scanRangesSet = (roomId: string, ranges: string[]) =>
  invoke<void>("scan_ranges_set", { roomId, ranges });
export const scanNow = (roomId: string) => invoke<void>("scan_now", { roomId });

export interface PairCode {
  /** `XXXX-XXXX` */
  code: string;
  until_ms: number;
}

/** Makes a new code; the earlier one stops working. */
export const pairStart = (roomId: string) => invoke<PairCode>("pair_start", { roomId });
export const pairStop = () => invoke<void>("pair_stop");

export const ruleNormalize = (text: string) => invoke<string>("rule_normalize", { text });
export const exeNormalize = (text: string) => invoke<string>("exe_normalize", { text });
export const folderNormalize = (text: string) => invoke<string>("folder_normalize", { text });
export const policyOptions = () => invoke<PolicyOptions>("policy_options");
export const listImport = (path: string, name: string) =>
  invoke<ImportedList>("list_import", { path, name });
export const policyDraftGet = (roomId: string) =>
  invoke<PolicyDraft>("policy_draft_get", { roomId });
export const policyDraftSet = (roomId: string, draft: PolicyDraft) =>
  invoke<void>("policy_draft_set", { roomId, draft });
export const policyImportRules = (path: string, list: RuleList, existing: string[]) =>
  invoke<Imported>("policy_import_rules", { path, list, existing });
/** Without `force` it fails when another administrator was faster. */
export const policyPublish = (roomId: string, force: boolean) =>
  invoke<ActionResult[]>("policy_publish", { roomId, force });
/** Takes the policy that stopped the last publication. */
export const policyAccept = (roomId: string) => invoke<void>("policy_accept", { roomId });
export const policyStatus = (roomId: string) => invoke<PolicyStatus>("policy_status", { roomId });
export const policyCopyFrom = (roomId: string, fromRoomId: string) =>
  invoke<void>("policy_copy_from", { roomId, fromRoomId });

export const layerSet = (change: LayerChange) => invoke<ActionResult[]>("layer_set", { change });
export const layerClear = () => invoke<ActionResult[]>("layer_clear");
export const templateSave = (name: string) => invoke<string>("template_save", { name });
export const templateList = () => invoke<TemplateInfo[]>("template_list");
export const templateDelete = (templateId: string) =>
  invoke<void>("template_delete", { templateId });
export const templateApply = (templateId: string) =>
  invoke<ActionResult[]>("template_apply", { templateId });
export const reportPcs = (roomId: string) =>
  invoke<JournalPage["pcs"]>("report_pcs", { roomId });
export const report = <K extends keyof Reports>(name: K, filter: ReportFilter) =>
  invoke<Reports[K]>(`report_${name}`, { filter });
export const reportExport = (filter: ReportFilter, path: string) =>
  invoke<void>("report_export", { filter, tzOffsetMin: -new Date().getTimezoneOffset(), path });
export const logsQuery = (filter: LogFilter) => invoke<JournalPage>("logs_query", { filter });

export const updateLoadPackage = (path: string) => invoke<void>("update_load_package", { path });
export const updateStatus = () => invoke<UpdateStatus>("update_status");
export const updatePush = (targets: Targets) => invoke<void>("update_push", { targets });
/** Leaves the computers that took the package back out and goes on with the others. */
export const updateGoOn = () => invoke<void>("update_go_on");
export const updateStop = () => invoke<void>("update_stop");
export const updateAutoSet = (on: boolean) => invoke<void>("update_auto_set", { on });

export const freezeStatus = (roomId: string) => invoke<PcFreeze[]>("freeze_status", { roomId });
export const freezeSet = (roomId: string, targets: Targets, args: FreezeSetArgs) =>
  invoke<ActionResult[]>("freeze_set", { roomId, targets, args });

export const onRoomState = (f: (s: RoomSnapshot | null) => void) =>
  listen<RoomSnapshot | null>("room_state", (e) => f(e.payload));
/** The open window of a computer is asked to control it. */
export const onControlAsked = (f: () => void) => listen("control_asked", f);
/** Files that are dropped on the window. */
export const onFilesDropped = (f: (paths: string[]) => void) =>
  getCurrentWebview().onDragDropEvent(({ payload }) => payload.type === "drop" && f(payload.paths));
export const onAdminLocked = (f: () => void) => listen("admin_locked", f);
export const onPairFull = (f: () => void) => listen("pair_full", f);
export const onRevocationsStale = (f: (stale: boolean) => void) =>
  listen<boolean>("revocations_stale", (e) => f(e.payload));
export const onDbDamaged = (f: () => void) => listen("db_damaged", f);
export const onTakenOver = (f: (owner: string) => void) =>
  listen<string>("taken_over", (e) => f(e.payload));
export const onCloseAsked = (f: () => void) => listen("close_asked", f);

const BACKUP = { name: "linor-org-backup.lnrkey", ext: "lnrkey" };

export const chooseBackupTarget = () =>
  save({ defaultPath: BACKUP.name, filters: [{ name: BACKUP.ext, extensions: [BACKUP.ext] }] });
export const chooseBackupSource = () =>
  open({ filters: [{ name: BACKUP.ext, extensions: [BACKUP.ext] }] });

export const chooseDiagTarget = () => saveAs("linor-teacher-diag", "zip");
export const diagSave = (path: string) => invoke<void>("diag_save", { path });

/** Characters that Windows forbids in a file name are replaced. */
const fileName = (name: string, ext: string) =>
  `${name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_").replace(/[. ]+$/, "")}.${ext}`;

const saveAs = (name: string, ext: string) =>
  save({ defaultPath: fileName(name, ext), filters: [{ name: ext, extensions: [ext] }] });
const openOnly = (ext: string) => open({ filters: [{ name: ext, extensions: [ext] }] });

export const chooseTeacherTarget = (name: string) => saveAs(name, "lnrteacher");
export const chooseTeacherFile = () => openOnly("lnrteacher");
export const choosePermitTarget = (name: string) => saveAs(name, "lnrpermit");
export const choosePermitFile = () => openOnly("lnrpermit");

export const chooseRecoveryTarget = () => saveAs("linor-recovery", "lnrrecovery");
export const chooseRecoveryFile = () => openOnly("lnrrecovery");

export const packageName = (room: string) => fileName(room, "lnrroom");

export const chooseRoomTarget = (room: string) => saveAs(room, "lnrroom");

export const chooseReportTarget = (name: string) =>
  save({ defaultPath: `${name.replace(/[<>:"/\\|?*]/g, "_")}.xlsx`, filters: [{ name: "Excel", extensions: ["xlsx"] }] });

export const chooseRuleFile = () => open({});
export const chooseCsv = () => open({ filters: [{ name: "CSV", extensions: ["csv", "txt"] }] });
export const choosePackage = () =>
  openOnly("lnrpkg");
