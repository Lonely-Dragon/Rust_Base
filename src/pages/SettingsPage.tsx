/// 设置页：卡片网格布局，占位示例项按需替换
export default function SettingsPage() {
  return (
    <div>
      <div className="page-title-row">
        <span className="page-title">设置</span>
      </div>

      <div className="settings-grid">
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
