import { Keyboard, Moon, Plus, RefreshCw, Search, Settings, Sun } from "lucide-react";
import { useMailStore } from "@/store/useMailStore";
import { isTauriRuntime } from "@/services/ipc";

export function Titlebar() {
  const accounts = useMailStore((s) => s.accounts);
  const searchQuery = useMailStore((s) => s.searchQuery);
  const setSearchQuery = useMailStore((s) => s.setSearchQuery);
  const syncing = useMailStore((s) => s.syncing);
  const triggerSync = useMailStore((s) => s.triggerSync);
  const theme = useMailStore((s) => s.theme);
  const toggleTheme = useMailStore((s) => s.toggleTheme);
  const setModal = useMailStore((s) => s.setModal);

  return (
    <header className="flex h-[46px] shrink-0 items-center justify-between gap-3 border-b border-[var(--border)] bg-[var(--bg-sidebar)] px-3.5 select-none">
      <div className="flex items-center gap-2.5 whitespace-nowrap font-bold text-[14px]">
        <div
          className="grid h-[26px] w-[26px] place-items-center rounded-[8px] text-[13px] font-extrabold text-white shadow-sm"
          style={{
            background: "linear-gradient(135deg, var(--accent), #6366f1)",
          }}
        >
          M
        </div>
        <span>MailHub</span>
        <span className="rounded-full bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent)]">
          {isTauriRuntime() ? "Tauri Desktop" : "Web Preview"}
        </span>
      </div>

      <div className="flex h-[31px] max-w-[500px] flex-1 items-center gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 focus-within:border-[var(--accent)]">
        <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
        <input
          id="global-search-input"
          type="text"
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          placeholder="跨所有邮箱全文搜索（发件人、主题、正文、验证码）..."
          className="w-full border-none bg-transparent text-[12.5px] text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
        />
        <button
          type="button"
          onClick={() => setModal("cmdPalette", true)}
          title="打开命令面板"
          className="cursor-pointer rounded border border-[var(--border)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10.5px] whitespace-nowrap text-[var(--text-muted)] hover:text-[var(--text-primary)]"
        >
          Ctrl K
        </button>
      </div>

      <div className="flex items-center gap-1.5">
        <button
          type="button"
          onClick={triggerSync}
          title="点击立即同步所有邮箱"
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[11.5px] text-[var(--text-secondary)] transition hover:border-[var(--accent)] hover:text-[var(--text-primary)]"
        >
          <span
            className={`h-2 w-2 rounded-full ${
              syncing
                ? "animate-pulse bg-[var(--accent)]"
                : "bg-[var(--success)]"
            }`}
          />
          <RefreshCw className={`h-3 w-3 ${syncing ? "animate-spin" : ""}`} />
          <span>{syncing ? "同步中..." : `${accounts.length} 账号已同步`}</span>
        </button>

        <button
          type="button"
          onClick={() => setModal("addAccount", true)}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[12px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        >
          <Plus className="h-3.5 w-3.5" />
          <span>添加邮箱</span>
        </button>

        <button
          type="button"
          onClick={() => setModal("settings", true)}
          title="设置中心"
          className="inline-flex cursor-pointer items-center rounded-md border border-[var(--border)] bg-[var(--bg-panel)] p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        >
          <Settings className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={() => setModal("shortcuts", true)}
          title="键盘快捷键"
          className="inline-flex cursor-pointer items-center rounded-md border border-[var(--border)] bg-[var(--bg-panel)] p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        >
          <Keyboard className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={toggleTheme}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[12px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        >
          {theme === "dark" ? (
            <>
              <Sun className="h-3.5 w-3.5" />
              <span>浅色</span>
            </>
          ) : (
            <>
              <Moon className="h-3.5 w-3.5" />
              <span>深色</span>
            </>
          )}
        </button>
      </div>
    </header>
  );
}
