import type { Todo } from "../types/todo";

interface Props {
  history: Todo[];
  onClose: () => void;
  onRestore: (id: string) => void;
  onClear: () => void;
}

function fmt(ms: number | null): string {
  if (!ms) return "-";
  const d = new Date(ms);
  return d.toLocaleString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function HistoryModal({ history, onClose, onRestore, onClear }: Props) {
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>历史归档</h2>
          <button className="icon-btn" onClick={onClose} title="关闭">
            ×
          </button>
        </div>
        <div className="modal-body">
          {history.length === 0 ? (
            <p className="muted">暂无历史记录。已完成任务会在次日自动归档到这里。</p>
          ) : (
            <ul className="history-list">
              {history.map((t) => (
                <li key={t.id}>
                  <div className="history-info">
                    <span className="history-text">{t.text}</span>
                    <span className="history-date">完成于 {fmt(t.completedAt)}</span>
                  </div>
                  <button className="small-btn" onClick={() => onRestore(t.id)}>
                    恢复
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="modal-footer">
          <button className="small-btn danger" onClick={onClear} disabled={history.length === 0}>
            清空历史
          </button>
        </div>
      </div>
    </div>
  );
}
