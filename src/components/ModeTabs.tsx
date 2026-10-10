/// 子页签切换，复刻 txgxgj mode_switch：88px 宽、圆角 4、
/// 选中 = 青色 22% 透明底 + 1px 青色描边
interface Props<T extends string> {
  value: T;
  options: [T, string][];
  onChange: (value: T) => void;
}

export default function ModeTabs<T extends string>({ value, options, onChange }: Props<T>) {
  return (
    <div className="mode-tabs">
      {options.map(([id, label]) => (
        <button
          key={id}
          type="button"
          className={`mode-tab${value === id ? " selected" : ""}`}
          onClick={() => onChange(id)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
