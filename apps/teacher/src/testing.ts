// Sample data for the tests.
import type { AgentInfo, PcInfo } from "./api";

export const pc = (over: Partial<PcInfo> = {}): PcInfo => ({
  agent_pk: "a1",
  pc_name: "PC-01",
  state: "active",
  online: true,
  connected: true,
  user: "Student",
  locked: false,
  agent_ver: "0.1.0",
  busy_owner: null,
  clock_bad: false,
  error: null,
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
