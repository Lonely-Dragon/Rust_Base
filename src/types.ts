export type PageId = "home" | "tasks" | "icons" | "logs" | "settings";

export type ToastKind = "info" | "warn" | "error";

/* ── 激活码体系 ──────────────────────────── */

export interface ActivationInfo {
  remaining: number;
  mac: string;
}

export interface ActivationState {
  code: string;
  savedCode: string;
  remaining: number | null;
  busy: boolean;
  autoActivating: boolean;
  lastError: string | null;
  verified: boolean;
}

/* ── 截图方式 ────────────────────────────── */

export interface WindowInfoDto {
  hwnd: number;
  title: string;
  exe: string;
  w: number;
  h: number;
  visible: boolean;
  background: boolean;
  connected: boolean;
}

export type CaptureMethod = "Wgc" | "BitBltRenderFull" | "BitBlt";

export interface CapturePayload {
  width: number;
  height: number;
  png_base64: string;
}

/* ── 图标库 ──────────────────────────────── */

export interface IconEntryDto {
  path: string;
  rel: string;
  bytes: number;
}

export interface IconsPayload {
  dir: string;
  entries: IconEntryDto[];
}

export interface ImportReportDto {
  added: number;
  skipped: number;
  deduped: number;
  failed: number;
  dest: string;
}

export interface DedupeReportDto {
  removed: number;
  bytes: number;
}

/** icons_delete 的返回：成功/失败明细 */
export interface DeleteReportDto {
  removed: number;
  failed: number;
  bytes: number;
  errors: string[];
}

export interface ImagePayload {
  width: number;
  height: number;
  data_url: string;
}

/* ── 任务骨架 ────────────────────────────── */

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

export type RecordStatus = "success" | "interrupted" | "failed";

export interface TaskRecord {
  id: number;
  mode: string;
  status: RecordStatus;
  message: string;
  at: string;
}

export interface LogEntry {
  id: number;
  level: "info" | "warn" | "error";
  text: string;
  at: string;
}

export interface TaskConfig {
  /** 当前页签对应的任务模式，顶栏「开始运行」执行它 */
  mode: string;
  counts: { taskA: number; taskB: number };
  checks: { taskA: boolean; taskB: boolean };
}
