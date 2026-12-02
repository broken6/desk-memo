import { useCallback, useEffect, useMemo, useRef, useState } from "react";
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
  type AppData,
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

function usePersistentData() {
  const [data, setData] = useState<AppData>(EMPTY_DATA);
  const [ready, setReady] = useState(false);
  const dataRef = useRef(data);
  dataRef.current = data;

  useEffect(() => {
    loadData().then((loaded) => {
      setData(loaded);
      setReady(true);
    });
  }, []);

  const update = useCallback((fn: (d: AppData) => AppData) => {
    setData((prev) => {
      const next = fn(prev);
      // Persist asynchronously; avoid blocking the animation frame.
      void saveData(next);
      return next;
    });
  }, []);

  return { data, setData, update, ready, dataRef };
}

export default function App() {
  const { data, setData, update, ready } = usePersistentData();
  const [showHistory, setShowHistory] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [pinned, setPinned] = useState(!data.settings.desktopEmbedded);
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
    setPinned(!data.settings.desktopEmbedded);
  }, [data.settings.desktopEmbedded]);

  // Listen for backend events.
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    onEvent("memo://focus-input", () => window.dispatchEvent(new Event("memo-focus-input"))).then((u) => unlisteners.push(u));
    onEvent("memo://open-settings", () => setShowSettings(true)).then((u) => unlisteners.push(u));
    onEvent("memo://lock-changed", (payload) => {
      const locked = (payload as { locked?: boolean })?.locked;
      if (typeof locked === "boolean") update((d) => ({ ...d, settings: { ...d.settings, locked } }));
    }).then((u) => unlisteners.push(u));
    onEvent("memo://opacity-changed", (payload) => {
      const opacity = (payload as { opacity?: number })?.opacity;
      if (typeof opacity === "number") update((d) => ({ ...d, settings: { ...d.settings, opacity } }));
    }).then((u) => unlisteners.push(u));
    // Global shortcut detaches from the desktop layer and pins the window.
    onEvent("memo://pin-state-changed", (payload) => {
      const pinned = (payload as { pinned?: boolean })?.pinned;
      if (typeof pinned === "boolean") {
        setPinned(pinned);
        update((d) => ({ ...d, settings: { ...d.settings, desktopEmbedded: !pinned } }));
      }
    }).then((u) => unlisteners.push(u));
    return () => unlisteners.forEach((u) => u());
  }, [update]);

  useEffect(() => {
    const onShow = () => setShowSettings(true);
    window.addEventListener("memo-open-settings", onShow);
    return () => window.removeEventListener("memo-open-settings", onShow);
  }, []);

  // Refresh from disk when the backend auto-archives across local midnight.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent("memo://archive-updated", () => {
      loadData().then(setData);
    }).then((u) => { unlisten = u; });
    return () => unlisten?.();
  }, []);

  const mapTodo = useCallback((id: string, fn: (t: Todo) => Todo) => {
    update((d) => ({
      ...d,
      todos: d.todos.map((t) => (t.id === id ? fn(t) : t)),
    }));
  }, [update]);

  function addTodo(text: string) {
    update((d) => {
      const minPos = d.todos.length ? Math.min(...d.todos.map((t) => t.position)) : 0;
      const todo = createTodo(text, minPos - 1);
      return { ...d, todos: [...d.todos, todo] };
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
      if (from < 0 || to < 0) return d;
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

  async function togglePin() {
    const embedded = await togglePinMode();
    setPinned(!embedded);
    patchSettings({ desktopEmbedded: embedded });
  }

  async function toggleLock() {
    const locked = await invokeToggleLock();
    patchSettings({ locked });
  }

  async function hideWindow() {
    await getCurrentWindow().hide();
  }

  if (!ready) {
    return <div className="app-shell loading">正在加载…</div>;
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
        onToggle={(id) => mapTodo(id, (t) => ({ ...t, completed: !t.completed, completedAt: !t.completed ? Date.now() : null }))}
        onStar={(id) => mapTodo(id, (t) => ({ ...t, starred: !t.starred }))}
        onDelete={(id) => update((d) => ({ ...d, todos: d.todos.filter((t) => t.id !== id) }))}
        onEditText={(id, text) => mapTodo(id, (t) => ({ ...t, text }))}
        onSetTimeRange={setTimeRange}
        onReorder={reorder}
      />
      <footer className="app-footer">
        <span>{data.todos.filter((t) => !t.completed).length} 项待办</span>
        <span>共 {data.todos.length} 项</span>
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
        />
      )}
    </div>
  );
}
