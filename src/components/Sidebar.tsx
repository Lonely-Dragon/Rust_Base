/// 左侧窄栏：图标在上、文字在下，选中项面板色背景 + 左侧 3px 青色条
import type { PageId } from "../types";

const ITEMS: { id: PageId; icon: string; label: string }[] = [
  { id: "home", icon: "▣", label: "主页" },
  { id: "tasks", icon: "▶", label: "任务" },
  { id: "icons", icon: "▦", label: "图标库" },
  { id: "logs", icon: "☰", label: "日志" },
];

const BOTTOM_ITEM: { id: PageId; icon: string; label: string } = {
  id: "settings",
  icon: "✦",
  label: "设置",
};

interface Props {
  page: PageId;
  onSelect: (page: PageId) => void;
}

export default function Sidebar({ page, onSelect }: Props) {
  const renderItem = ({ id, icon, label }: { id: PageId; icon: string; label: string }) => (
    <button
      key={id}
      type="button"
      className={`sidebar-item${page === id ? " selected" : ""}`}
      onClick={() => onSelect(id)}
    >
      <span className="icon">{icon}</span>
      <span className="label">{label}</span>
    </button>
  );

  return (
    <nav className="sidebar">
      {ITEMS.map(renderItem)}
      <div className="sidebar-spacer" />
      {renderItem(BOTTOM_ITEM)}
    </nav>
  );
}
