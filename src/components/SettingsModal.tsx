import { useState } from "react";
import type { Settings } from "../types/todo";
import { exportBackup, setAutostart, togglePinMode } from "../utils/storage";

interface Props {
  settings: Settings;
  pinned: boolean;
  onChange: (patch: Partial<Settings>) => void;
  onClose: () => void;
  onToggleLock: () => void;
}

export function SettingsModal({ settings, pinned, onChange, onClose, onToggleLock }: Props) {
  const [message, setMessage] = useState("");

  async function doExport(format: "json" | "markdown") {
    try {
      const path = await exportBackup(format);
      setMessage(`备份已导出到：${path}`);
    } catch (e) {
      setMessage(`导出失败：${String(e)}`);
    }
  }

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>设置</h2>
          <button className="icon-btn" onClick={onClose} title="关闭">
            ×
          </button>
        </div>
        <div className="modal-body settings-body">
          <label className="setting-row">
            <span>背景透明度</span>
            <input
              type="range"
              min={0.15}
              max={1}
              step={0.01}
              value={settings.opacity}
              onChange={(e) => onChange({ opacity: Number(e.target.value) })}
            />
            <span className="setting-value">{Math.round(settings.opacity * 100)}%</span>
          </label>

          <label className="setting-row">
            <span>锁定窗口位置</span>
            <input
              type="checkbox"
              checked={settings.locked}
              onChange={onToggleLock}
            />
          </label>

          <label className="setting-row">
            <span>贴合桌面 / 置顶</span>
            <button
              className="small-btn"
              onClick={async () => {
                await togglePinMode();
                onChange({ desktopEmbedded: !settings.desktopEmbedded });
              }}
            >
              {pinned ? "当前置顶 · 点击贴桌面" : "当前贴桌面 · 点击置顶"}
            </button>
          </label>

          <label className="setting-row">
            <span>开机自动启动</span>
            <input
              type="checkbox"
              checked={settings.autostart}
              onChange={async (e) => {
                const enabled = e.target.checked;
                onChange({ autostart: enabled });
                try {
                  await setAutostart(enabled);
                } catch (err) {
                  setMessage(`自启设置失败：${String(err)}`);
                }
              }}
            />
          </label>

          <div className="setting-row column">
            <span>数据备份</span>
            <div className="export-buttons">
              <button className="small-btn" onClick={() => doExport("json")}>
                导出 JSON
              </button>
              <button className="small-btn" onClick={() => doExport("markdown")}>
                导出 Markdown
              </button>
            </div>
            {message && <p className="hint-text">{message}</p>}
          </div>

          <div className="setting-row column">
            <span>全局快捷键</span>
            <code className="shortcut-code">Ctrl + Shift + Space</code>
            <span className="muted tiny">一键呼出并聚焦输入框</span>
          </div>

          <div className="setting-row column">
            <span>数据目录</span>
            <code className="path-code">%APPDATA%\desk-memo</code>
          </div>
        </div>
      </div>
    </div>
  );
}
