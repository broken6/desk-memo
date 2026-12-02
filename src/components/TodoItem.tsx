import { useEffect, useRef, useState } from "react";
import {
  formatTimeRange,
  timeStatus,
  type TimeRange,
  type Todo,
} from "../types/todo";

interface Props {
  todo: Todo;
  now: number;
  onToggle: (id: string) => void;
  onStar: (id: string) => void;
  onDelete: (id: string) => void;
  onEditText: (id: string, text: string) => void;
  onSetTimeRange: (id: string, range: TimeRange) => void;
  onDragStart: (e: React.DragEvent, id: string) => void;
  onDragOver: (e: React.DragEvent) => void;
  onDrop: (e: React.DragEvent, id: string) => void;
}

function formatReminder(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function toLocalInput(ms: number | null | undefined): string {
  if (!ms) return "";
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function fromLocalInput(v: string): number | null {
  return v ? new Date(v).getTime() : null;
}

const EMPTY_RANGE: TimeRange = {
  startAt: null,
  endAt: null,
  notifyOnStart: false,
  notifyBeforeEnd: false,
};

export function TodoItem({
  todo,
  now,
  onToggle,
  onStar,
  onDelete,
  onEditText,
  onSetTimeRange,
  onDragStart,
  onDragOver,
  onDrop,
}: Props) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(todo.text);
  const [showTime, setShowTime] = useState(false);
  const [range, setRange] = useState<TimeRange>(EMPTY_RANGE);
  const [error, setError] = useState("");
  const editRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (editing) editRef.current?.focus();
  }, [editing]);

  // Re-seed the popover draft whenever it is opened for this todo.
  function openTime() {
    setRange({
      startAt: todo.startAt ?? null,
      endAt: todo.endAt ?? null,
      notifyOnStart: todo.notifyOnStart ?? false,
      notifyBeforeEnd: todo.notifyBeforeEnd ?? false,
    });
    setError("");
    setShowTime(true);
  }

  function commitEdit() {
    const text = draft.trim();
    if (text) onEditText(todo.id, text);
    else setDraft(todo.text);
    setEditing(false);
  }

  const rangeLabel = formatTimeRange(todo.startAt, todo.endAt);
  const hasRange = !!(todo.startAt || todo.endAt);
  const status = timeStatus(todo, now);
  const invalid = !!(range.startAt && range.endAt && range.endAt < range.startAt);

  function saveRange() {
    if (invalid) {
      setError("结束时间不能早于开始时间");
      return;
    }
    onSetTimeRange(todo.id, range);
    setShowTime(false);
  }

  function clearRange() {
    setRange(EMPTY_RANGE);
    setError("");
    onSetTimeRange(todo.id, EMPTY_RANGE);
    setShowTime(false);
  }

  return (
    <li
      className={`todo-item ${todo.completed ? "is-done" : ""} ${todo.starred ? "is-starred" : ""}`}
      draggable
      onDragStart={(e) => onDragStart(e, todo.id)}
      onDragOver={onDragOver}
      onDrop={(e) => onDrop(e, todo.id)}
    >
      <div className="todo-main">
        <span className="drag-handle" title="拖拽排序" aria-hidden>
          ⠿
        </span>
        <input
          type="checkbox"
          className="todo-check"
          checked={todo.completed}
          onChange={() => onToggle(todo.id)}
          aria-label={todo.completed ? "标记为未完成" : "标记为完成"}
        />
        <div className="todo-content">
          {editing ? (
            <input
              ref={editRef}
              className="todo-text-edit"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commitEdit}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitEdit();
                if (e.key === "Escape") {
                  setDraft(todo.text);
                  setEditing(false);
                }
              }}
            />
          ) : (
            <span className="todo-text" onDoubleClick={() => setEditing(true)} title="双击编辑">
              {todo.text}
            </span>
          )}
          {hasRange && rangeLabel && (
            <span
              className={`time-range time-${status}`}
              title="时间范围"
            >
              🕐 {rangeLabel}
            </span>
          )}
        </div>
        <div className="todo-actions">
          {/* Legacy single reminder badge (backwards compatible display). */}
          {todo.reminderAt && !todo.completed && (
            <span className="reminder-badge" title="提醒时间">
              ⏰ {formatReminder(todo.reminderAt)}
            </span>
          )}
          <button className="icon-btn star-btn" onClick={() => onStar(todo.id)} title={todo.starred ? "取消星标" : "标记重要"}>
            {todo.starred ? "★" : "☆"}
          </button>
          <button className="icon-btn time-btn" onClick={() => (showTime ? setShowTime(false) : openTime())} title="设置时间范围 / 提醒">
            ⏱
          </button>
          <button className="icon-btn delete-btn" onClick={() => onDelete(todo.id)} title="删除">
            ×
          </button>
        </div>
      </div>

      {showTime && (
        <div className="time-popover">
          <label className="time-field">
            <span>开始时间</span>
            <input
              type="datetime-local"
              value={toLocalInput(range.startAt)}
              onChange={(e) => {
                setRange((r) => ({ ...r, startAt: fromLocalInput(e.target.value) }));
                setError("");
              }}
            />
          </label>
          <label className="time-field">
            <span>结束时间</span>
            <input
              type="datetime-local"
              value={toLocalInput(range.endAt)}
              onChange={(e) => {
                setRange((r) => ({ ...r, endAt: fromLocalInput(e.target.value) }));
                setError("");
              }}
            />
          </label>
          <label className="time-check">
            <input
              type="checkbox"
              checked={range.notifyOnStart}
              onChange={(e) => setRange((r) => ({ ...r, notifyOnStart: e.target.checked }))}
            />
            开始时提醒
          </label>
          <label className="time-check">
            <input
              type="checkbox"
              checked={range.notifyBeforeEnd}
              onChange={(e) => setRange((r) => ({ ...r, notifyBeforeEnd: e.target.checked }))}
            />
            结束前 15 分钟提醒
          </label>
          {invalid && <p className="time-error">结束时间不能早于开始时间</p>}
          {error && !invalid && <p className="time-error">{error}</p>}
          <div className="time-actions">
            <button className="small-btn" onClick={clearRange}>清除全部</button>
            <button className="small-btn" onClick={() => setShowTime(false)}>取消</button>
            <button className="small-btn primary" onClick={saveRange} disabled={invalid}>确定</button>
          </div>
        </div>
      )}
    </li>
  );
}
