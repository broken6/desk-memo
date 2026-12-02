interface Props {
  locked: boolean;
  pinned: boolean;
  onToggleLock: () => void;
  onTogglePin: () => void;
  onOpenHistory: () => void;
  onOpenSettings: () => void;
  onClearCompleted: () => void;
  onHide: () => void;
}

export function TitleBar({
  locked,
  pinned,
  onToggleLock,
  onTogglePin,
  onOpenHistory,
  onOpenSettings,
  onClearCompleted,
  onHide,
}: Props) {
  return (
    <header className={`title-bar ${locked ? "" : "draggable"}`}>
      <span className="title-logo">📝</span>
      <span className="title-name">Desk Memo</span>
      <div className="title-actions no-drag">
        <button className="icon-btn" onClick={onTogglePin} title={pinned ? "切换为贴桌面" : "切换为置顶"}>
          {pinned ? "📌" : "🖥"}
        </button>
        <button className="icon-btn" onClick={onToggleLock} title={locked ? "解锁位置" : "锁定位置"}>
          {locked ? "🔒" : "🔓"}
        </button>
        <button className="icon-btn" onClick={onClearCompleted} title="清理已完成">
          🧹
        </button>
        <button className="icon-btn" onClick={onOpenHistory} title="历史记录">
          🕘
        </button>
        <button className="icon-btn" onClick={onOpenSettings} title="设置">
          ⚙
        </button>
        <button className="icon-btn" onClick={onHide} title="隐藏到托盘">
          ─
        </button>
      </div>
    </header>
  );
}
