export interface Todo {
  id: string;
  text: string;
  completed: boolean;
  starred: boolean;
  reminderAt: number | null; // 保留兼容旧数据
  completedAt: number | null;
  createdAt: number;
  position: number;
  startAt?: number | null;
  endAt?: number | null;
  notifyOnStart?: boolean;
  notifyBeforeEnd?: boolean;
}

export interface Settings {
  opacity: number;
  locked: boolean;
  desktopEmbedded: boolean;
  autostart: boolean;
  windowX: number | null;
  windowY: number | null;
  windowWidth: number;
  windowHeight: number;
}

export interface AppData {
  todos: Todo[];
  history: Todo[];
  settings: Settings;
}

export const DEFAULT_SETTINGS: Settings = {
  opacity: 0.72,
  locked: false,
  desktopEmbedded: true,
  autostart: false,
  windowX: null,
  windowY: null,
  windowWidth: 340,
  windowHeight: 460,
};

export const EMPTY_DATA: AppData = {
  todos: [],
  history: [],
  settings: DEFAULT_SETTINGS,
};

export function createTodo(text: string, position: number): Todo {
  return {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    text: text.trim(),
    completed: false,
    starred: false,
    reminderAt: null,
    completedAt: null,
    createdAt: Date.now(),
    position,
    startAt: null,
    endAt: null,
    notifyOnStart: false,
    notifyBeforeEnd: false,
  };
}

/** Payload for the unified time-range editor popover. */
export interface TimeRange {
  startAt: number | null;
  endAt: number | null;
  notifyOnStart: boolean;
  notifyBeforeEnd: boolean;
}

/** Format a time range into a compact label (same-day / cross-day / start-only / end-only). */
export function formatTimeRange(
  startAt: number | null | undefined,
  endAt: number | null | undefined,
): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  const datePart = (ms: number) => {
    const d = new Date(ms);
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  };
  const timePart = (ms: number) => {
    const d = new Date(ms);
    return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  };
  const sameDay = (a: number, b: number) => {
    const da = new Date(a);
    const db = new Date(b);
    return da.getFullYear() === db.getFullYear()
      && da.getMonth() === db.getMonth()
      && da.getDate() === db.getDate();
  };
  if (startAt && endAt) {
    return sameDay(startAt, endAt)
      ? `${datePart(startAt)} ${timePart(startAt)} ~ ${timePart(endAt)}`
      : `${datePart(startAt)} ${timePart(startAt)} ~ ${datePart(endAt)} ${timePart(endAt)}`;
  }
  if (startAt) return `${datePart(startAt)} ${timePart(startAt)} 起`;
  if (endAt) return `截止 ${datePart(endAt)} ${timePart(endAt)}`;
  return "";
}

/** Time-range status used for the colour of the compact sub-row. */
export type TimeStatus = "none" | "upcoming" | "ongoing" | "overdue";

export function timeStatus(todo: Todo, now: number): TimeStatus {
  const startAt = todo.startAt ?? null;
  const endAt = todo.endAt ?? null;
  if (!startAt && !endAt) return "none";
  if (endAt && now > endAt && !todo.completed) return "overdue";
  const started = startAt ? now >= startAt : true; // end-only: treat as upcoming until due
  const notEnded = endAt ? now <= endAt : true;
  if (started && notEnded && startAt) return "ongoing";
  return "upcoming";
}

/** Mirror of the Rust sort rule: unfinished first, starred first within each group. */
export function sortTodos(todos: Todo[]): Todo[] {
  return [...todos].sort((a, b) => {
    if (a.completed !== b.completed) return a.completed ? 1 : -1;
    if (a.starred !== b.starred) return a.starred ? -1 : 1;
    if (a.position !== b.position) return a.position - b.position;
    return a.createdAt - b.createdAt;
  });
}
