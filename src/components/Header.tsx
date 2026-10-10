import type { ActivationState, TaskConfig } from "../types";

// 计算当前配置下的执行轮数（一键执行 = 勾选项次数之和）
export function currentCount(config: TaskConfig): number {
  if (config.mode === "任务A") return config.counts.taskA;
  if (config.mode === "任务B") return config.counts.taskB;
  return (
    (config.checks.taskA ? config.counts.taskA : 0) +
    (config.checks.taskB ? config.counts.taskB : 0)
  );
}

// 秒数 → 「X天X小时X分」可读文本（对应 Rust format_remaining）
export function formatRemaining(seconds: number): string {
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const mins = Math.floor((seconds % 3600) / 60);
  if (days > 0) return `${days}天${hours}小时`;
  if (hours > 0) return `${hours}小时${mins}分`;
  return `${mins}分钟`;
}

export interface ActivationProps {
  activation: ActivationState;
  onCodeChange: (code: string) => void;
  onActivate: () => void;
  onQuery: () => void;
}

interface Props {
  running: boolean;
  config: TaskConfig;
  activation: ActivationState;
  onCodeChange: (code: string) => void;
  onActivate: () => void;
  onQuery: () => void;
  onToggle: () => void;
}

export default function Header({
  running,
  config,
  activation,
  onCodeChange,
  onActivate,
  onQuery,
  onToggle,
}: Props) {
  const activated = activation.verified && (activation.remaining ?? 0) > 0;
  const matchesSaved = activation.code.trim() !== "" && activation.code.trim() === activation.savedCode;

  return (
    <header className="header">
      <div className="avatar">🛠️</div>
      <span className="app-title">Desktop Template</span>

      {/* 激活区（移植自 txgxgj header） */}
      <div className="activation-row">
        <span className="field-label">激活code</span>
        <input
          className="activation-input"
          value={activation.code}
          onChange={(e) => onCodeChange(e.target.value)}
          placeholder="请输入激活码"
          disabled={activation.busy}
        />
        {activation.lastError && !activation.busy && (
          <span className="activation-error">{activation.lastError}</span>
        )}
        {activation.busy ? (
          <span className="hint">校验中…</span>
        ) : (
          <>
            <button type="button" className="btn" onClick={onActivate}>
              {matchesSaved ? "解除激活" : "激活"}
            </button>
            {matchesSaved && (
              <>
                {activation.remaining !== null && (
                  <span className="hint">剩余 {formatRemaining(activation.remaining)}</span>
                )}
                <button type="button" className="btn" onClick={onQuery}>
                  查询
                </button>
              </>
            )}
            <span className={activated ? "activation-ok" : "activation-bad"}>
              {activated ? "已激活" : "未激活"}
            </span>
          </>
        )}
      </div>

      <div className="header-spacer" />

      <button type="button" className="btn btn-primary" onClick={onToggle}>
        {running ? "停止运行" : "开始运行"} (F9)
      </button>
      <span className="hint">
        {config.mode === "一键执行"
          ? `将执行 ${currentCount(config)} 轮`
          : `目标：${config.mode}`}
      </span>
    </header>
  );
}
