import { useCallback, useEffect, useMemo, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { HistoryModal } from "./components/HistoryModal";
import { QuickInput } from "./components/QuickInput";
import { SettingsModal } from "./components/SettingsModal";
import { TitleBar } from "./components/TitleBar";
import { TodoList } from "./components/TodoList";
import {
  createTodo,
  EMPTY_DATA,
  sortTodos,
  type Settings,
  type TimeRange,
  type Todo,
} from "./types/todo";
import {
  loadData,
  onEvent,
  saveData,
  toggleLock as invokeToggleLock,
  togglePinMode,
} from "./utils/storage";
import { SaveQueue, type Edit } from "./utils/saveQueue";

function usePersistentData() {
  const [view, setView] = useState({ data: EMPTY_DATA, pending: 0, error: null as string | null });
  const [ready, setReady] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [queue] = useState(() => new SaveQueue(saveData, setView));
  const refresh = useCallback(async () => {
    try {
      queue.accept(await loadData());
      setReady(true);
      setLoadError(null);
    } catch (error) {
      setLoadError(String(error));
    }
  }, [queue]);
  const update = useCallback((edit: Edit) => queue.enqueue(edit), [queue]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    onEvent("memo://data-changed", () => { void refresh(); }).then((stop) => {
      if (disposed) stop();
      else {
        unlisten = stop;
        void refresh();
      }
    }).catch((error) => { if (!disposed) setLoadError(String(error)); });
    return () => { disposed = true; unlisten?.(); };
  }, [refresh]);

  return { ...view, ready, loadError, refresh, update, retrySave: () => queue.retry() };
}

export default function App() {
  const { data, update, ready, pending, error, loadError, refresh, retrySave } = usePersistentData();
  const [actionError, setActionError] = useState<string | null>(null);
  const [showHistory, setShowHistory] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const pinned = !data.settings.desktopEmbedded;
  // Refreshed every 30s so time-range "ongoing / overdue" colours stay current.
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, []);

  const sorted = useMemo(() => sortTodos(data.todos), [data.todos]);

  // Opacity is the single source of transparency (no system Mica/Acrylic backdrop).
  // Drive the background, border, shadow and blur together so the slider has a
  // clearly visible effect across the whole range.
  useEffect(() => {
    const o = data.settings.opacity;
    const root = document.documentElement;
    root.style.setProperty("--memo-opacity", String(o));
    // Frame/shadow/inner highlight fade out with the background; blur eases off
    // at low opacity so the widget can look "nearly invisible" when asked to.
    root.style.setProperty("--memo-border-alpha", String(0.15 + 0.4 * o));
    root.style.setProperty("--memo-shadow-alpha", String(0.05 + 0.13 * o));
    root.style.setProperty("--memo-inner-alpha", String(0.25 + 0.45 * o));
    root.style.setProperty("--memo-blur", `${Math.round(6 + 12 * o)}px`);
  }, [data.settings.opacity]);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    function register(event: string, handler: (payload: unknown) => void) {
      onEvent(event, handler).then((stop) => {
        if (disposed) stop();
        else unlisteners.push(stop);
      }).catch((error) => console.error(`Could not listen to ${event}`, error));
    }
    register("memo://focus-input", () => window.dispatchEvent(new Event("memo-focus-input")));
    register("memo://open-settings", () => setShowSettings(true));
    register("memo://save-failed", (payload) => setActionError(String(payload)));
    return () => { disposed = true; unlisteners.forEach((stop) => stop()); };
  }, []);

  useEffect(() => {
    const onShow = () => setShowSettings(true);
    window.addEventListener("memo-open-settings", onShow);
    return () => window.removeEventListener("memo-open-settings", onShow);
  }, []);

  const mapTodo = useCallback((id: string, fn: (t: Todo) => Todo) => {
    update((d) => ({
      ...d,
      todos: d.todos.map((t) => (t.id === id ? fn(t) : t)),
    }));
  }, [update]);

  function addTodo(text: string) {
    const todo = createTodo(text, 0);
    update((d) => {
      if (d.todos.some((t) => t.id === todo.id) || d.history.some((t) => t.id === todo.id)) return d;
      const minPos = d.todos.length ? Math.min(...d.todos.map((t) => t.position)) : 0;
      return { ...d, todos: [...d.todos, { ...todo, position: minPos - 1 }] };
    });
  }

  function clearCompleted() {
    update((d) => ({ ...d, todos: d.todos.filter((t) => !t.completed) }));
  }

  function clearHistory() {
    update((d) => ({ ...d, history: [] }));
  }

  function restoreFromHistory(id: string) {
    update((d) => {
      const item = d.history.find((t) => t.id === id);
      if (!item) return d;
      return {
        ...d,
        history: d.history.filter((t) => t.id !== id),
        todos: [...d.todos, { ...item, completed: false, completedAt: null }],
      };
    });
  }

  function reorder(dragId: string, targetId: string) {
    update((d) => {
      const list = sortTodos(d.todos);
      const from = list.findIndex((t) => t.id === dragId);
      const to = list.findIndex((t) => t.id === targetId);
      if (from < 0 || to < 0 || from === to) return d;
      const [moved] = list.splice(from, 1);
      list.splice(to, 0, moved);
      const reindexed = list.map((t, i) => ({ ...t, position: i }));
      return { ...d, todos: reindexed };
    });
  }

  function setTimeRange(id: string, range: TimeRange) {
    mapTodo(id, (t) => ({
      ...t,
      startAt: range.startAt,
      endAt: range.endAt,
      notifyOnStart: range.notifyOnStart,
      notifyBeforeEnd: range.notifyBeforeEnd,
    }));
  }

  function patchSettings(patch: Partial<Settings>) {
    update((d) => ({ ...d, settings: { ...d.settings, ...patch } }));
  }

  async function runWindowAction(action: () => Promise<void>) {
    setActionError(null);
    try {
      await action();
      await refresh();
    } catch (error) {
      setActionError(String(error));
    }
  }

  const togglePin = () => runWindowAction(togglePinMode);
  const toggleLock = () => runWindowAction(invokeToggleLock);

  async function hideWindow() {
    await getCurrentWindow().hide();
  }

  if (!ready) {
    return <div className="app-shell loading">{loadError ? (
      <div role="alert">加载失败：{loadError} <button className="small-btn" onClick={refresh}>重试</button></div>
    ) : "正在加载…"}</div>;
  }

  return (
    <div className={`app-shell ${data.settings.locked ? "locked" : ""}`}>
      <TitleBar
        locked={data.settings.locked}
        pinned={pinned}
        onToggleLock={toggleLock}
        onTogglePin={togglePin}
        onOpenHistory={() => setShowHistory(true)}
        onOpenSettings={() => setShowSettings(true)}
        onClearCompleted={clearCompleted}
        onHide={hideWindow}
      />
      <QuickInput onAdd={addTodo} />
      <TodoList
        todos={sorted}
        now={now}
        onToggle={(id) => {
          const completed = !data.todos.find((t) => t.id === id)?.completed;
          const completedAt = completed ? Date.now() : null;
          mapTodo(id, (t) => ({ ...t, completed, completedAt }));
        }}
        onStar={(id) => {
          const starred = !data.todos.find((t) => t.id === id)?.starred;
          mapTodo(id, (t) => ({ ...t, starred }));
        }}
        onDelete={(id) => update((d) => ({ ...d, todos: d.todos.filter((t) => t.id !== id) }))}
        onEditText={(id, text) => mapTodo(id, (t) => ({ ...t, text }))}
        onSetTimeRange={setTimeRange}
        onReorder={reorder}
      />
      {error && <div role="alert">
        更改尚未保存：{error} <button className="small-btn" onClick={retrySave}>重试保存</button>
      </div>}
      {loadError && <div role="alert">
        刷新失败：{loadError} <button className="small-btn" onClick={refresh}>重试刷新</button>
      </div>}
      {actionError && <div role="alert">窗口设置未保存：{actionError}</div>}
      <footer className="app-footer">
        <span>{data.todos.filter((t) => !t.completed).length} 项待办</span>
        <span>{pending > 0 && !error ? "正在保存… · " : ""}共 {data.todos.length} 项</span>
      </footer>

      {showHistory && (
        <HistoryModal
          history={data.history}
          onClose={() => setShowHistory(false)}
          onRestore={restoreFromHistory}
          onClear={clearHistory}
        />
      )}
      {showSettings && (
        <SettingsModal
          settings={data.settings}
          pinned={pinned}
          onChange={patchSettings}
          onClose={() => setShowSettings(false)}
          onToggleLock={toggleLock}
          onTogglePin={togglePin}
        />
      )}
    </div>
  );
}
