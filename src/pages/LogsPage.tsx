import { useEffect, useRef, useState } from "react";
import type { LogEntry } from "../types";

interface Props {
  logs: LogEntry[];
  onClear: () => void;
}

/// 日志页：等宽字体内容区，默认自动滚动到底部（对齐 txgxgj 日志页行为）
export default function LogsPage({ logs, onClear }: Props) {
  const [autoScroll, setAutoScroll] = useState(true);
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (autoScroll && boxRef.current) {
      boxRef.current.scrollTop = boxRef.current.scrollHeight;
    }
  }, [logs, autoScroll]);

  return (
    <div>
      <div className="log-toolbar">
        <span className="page-title" style={{ fontSize: 14, fontWeight: 600 }}>
          运行日志
        </span>
        <label className="field-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <input
            type="checkbox"
            checked={autoScroll}
            onChange={(e) => setAutoScroll(e.target.checked)}
          />
          自动滚动
        </label>
        <span className="hint">共 {logs.length} 条</span>
        <div style={{ flex: 1 }} />
        <button type="button" className="btn" onClick={onClear}>
          清空
        </button>
      </div>
      <div className="hint" style={{ marginBottom: 8 }}>
        日志来源：任务生命周期事件（task-started / task-progress / task-record），实时推送到前端内存。
      </div>

      <div className="log-content" ref={boxRef}>
        {logs.length === 0 ? (
          <div className="hint">暂无日志</div>
        ) : (
          logs.map((l) => (
            <div key={l.id} className={`log-line ${l.level}`}>
              <span className="at">{l.at}</span>
              <span className="text">{l.text}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
