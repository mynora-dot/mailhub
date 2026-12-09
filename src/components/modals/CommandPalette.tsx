import { useEffect, useRef, useState } from "react";
import { useMailStore } from "@/store/useMailStore";

export function CommandPalette() {
  const open = useMailStore((s) => s.cmdPaletteOpen);
  const setModal = useMailStore((s) => s.setModal);
  const openCompose = useMailStore((s) => s.openCompose);
  const triggerSync = useMailStore((s) => s.triggerSync);
  const toggleTheme = useMailStore((s) => s.toggleTheme);
  const toggleDensity = useMailStore((s) => s.toggleDensity);
  const markAllRead = useMailStore((s) => s.markAllRead);

  const [query, setQuery] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      window.setTimeout(() => inputRef.current?.focus(), 30);
    }
  }, [open]);

  if (!open) return null;

  const commands = [
    { label: "✏️ 撰写新邮件", kbd: "C", run: () => openCompose() },
    {
      label: "➕ 添加新邮箱账号（自动识别国内/全球服务商）",
      kbd: "",
      run: () => setModal("addAccount", true),
    },
    { label: "🔄 立即同步所有邮箱", kbd: "", run: () => triggerSync() },
    { label: "🌙 切换浅色 / 深色主题", kbd: "", run: () => toggleTheme() },
    { label: "☰ 切换舒适 / 紧凑列表密度", kbd: "", run: () => toggleDensity() },
    {
      label: "⚙️ 打开 MailHub 设置中心",
      kbd: "",
      run: () => setModal("settings", true),
    },
    { label: "✓ 将全部邮件标为已读", kbd: "", run: () => markAllRead() },
  ];

  const q = query.trim().toLowerCase();
  const filtered = commands.filter((c) => c.label.toLowerCase().includes(q));

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && setModal("cmdPalette", false)}
      className="fixed inset-0 z-50 flex items-start justify-center bg-slate-950/50 p-5 pt-[10vh] backdrop-blur-[2px]"
    >
      <div className="w-full max-w-[520px] overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="输入命令...（如：写邮件、添加邮箱、深色、设置）"
          className="w-full border-b border-[var(--border)] bg-[var(--bg-panel)] px-4 py-3.5 text-[14px] outline-none"
        />
        <div className="max-h-[320px] overflow-y-auto p-1.5">
          {filtered.length === 0 ? (
            <div className="py-6 text-center text-[var(--text-muted)]">
              无匹配命令
            </div>
          ) : (
            filtered.map((cmd, i) => (
              <button
                key={i}
                type="button"
                onClick={() => {
                  setModal("cmdPalette", false);
                  cmd.run();
                }}
                className="flex w-full cursor-pointer items-center justify-between rounded-lg px-3 py-2.5 text-left text-[13px] hover:bg-[var(--bg-active)] hover:text-[var(--accent)]"
              >
                <span>{cmd.label}</span>
                {cmd.kbd && (
                  <span className="rounded border border-[var(--border)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-muted)]">
                    {cmd.kbd}
                  </span>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
