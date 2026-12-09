import { X } from "lucide-react";
import { useMailStore } from "@/store/useMailStore";

const SHORTCUTS: [string, string][] = [
  ["打开命令面板", "Ctrl + K"],
  ["撰写新邮件", "C"],
  ["上一封 / 下一封邮件", "K / J"],
  ["归档当前邮件", "E"],
  ["加星标 / 取消星标", "S"],
  ["回复当前邮件", "R"],
  ["快速回复发送", "Ctrl + Enter"],
  ["关闭弹窗", "Esc"],
];

export function ShortcutsModal() {
  const open = useMailStore((s) => s.shortcutsOpen);
  const setModal = useMailStore((s) => s.setModal);

  if (!open) return null;

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && setModal("shortcuts", false)}
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-5 backdrop-blur-[2px]"
    >
      <div className="w-full max-w-[430px] overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4.5 py-3.5 text-[14px] font-bold">
          <span>⌨️ 键盘快捷键</span>
          <button
            type="button"
            onClick={() => setModal("shortcuts", false)}
            className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        <div className="px-4.5 py-2">
          {SHORTCUTS.map(([label, keys]) => (
            <div
              key={label}
              className="flex items-center justify-between border-b border-[var(--border)] py-2.5 text-[12.5px] last:border-b-0"
            >
              <span>{label}</span>
              <span className="rounded border border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-muted)]">
                {keys}
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
