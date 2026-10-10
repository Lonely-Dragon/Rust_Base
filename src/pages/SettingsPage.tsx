import { useState } from "react";

/// 设置页：卡片网格布局，占位示例项按需替换
export default function SettingsPage() {
  const [defaultCount, setDefaultCount] = useState(3);
  const [autoStart, setAutoStart] = useState(false);

  return (
    <div>
      <div className="page-title-row">
        <span className="page-title">设置</span>
      </div>

      <div className="settings-grid">
        <div className="card settings-card">
          <h3>运行参数</h3>
          <div className="settings-row">
            <span>默认执行轮数</span>
            <input
              type="number"
              className="count-input"
              min={1}
              max={99}
              value={defaultCount}
              onChange={(e) => setDefaultCount(Math.min(99, Math.max(1, Math.floor(Number(e.target.value) || 1))))}
            />
          </div>
          <div className="settings-row">
            <span>启动后自动开始首个任务</span>
            <input
              type="checkbox"
              checked={autoStart}
              onChange={(e) => setAutoStart(e.target.checked)}
            />
          </div>
        </div>

        <div className="card settings-card">
          <h3>关于</h3>
          <div className="settings-row">
            <span>应用</span>
            <span className="field-label">Desktop Template</span>
          </div>
          <div className="settings-row">
            <span>版本</span>
            <span className="field-label">0.1.0</span>
          </div>
          <div className="settings-row">
            <span>技术栈</span>
            <span className="field-label">Tauri v2 + React 19 + TypeScript</span>
          </div>
        </div>
      </div>
    </div>
  );
}
