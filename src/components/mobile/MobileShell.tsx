import { useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  Clock,
  FileEdit,
  Inbox,
  Menu,
  Moon,
  Paperclip,
  PenSquare,
  Plus,
  RefreshCw,
  Search,
  Settings,
  SlidersHorizontal,
  Star,
  Sun,
  X,
} from "lucide-react";
import { useFilteredEmails } from "@/components/MailList";
import { MailReader } from "@/components/MailReader";
import { useMailStore } from "@/store/useMailStore";
import type { AccountGroup, FolderId, MailFilter } from "@/types/mail";

type MobileTab = "inbox" | "starred" | "snoozed" | "drafts" | "settings";

const GROUPS: AccountGroup[] = ["国内常用", "工作企业邮", "海外邮箱"];
const ACCENTS = ["#2563eb", "#6366f1", "#16a34a", "#ea580c", "#e11d48"];
const FILTERS: { id: MailFilter; label: string }[] = [
  { id: "all", label: "全部" },
  { id: "unread", label: "未读" },
  { id: "otp", label: "验证码" },
  { id: "attachment", label: "含附件" },
];

const TAB_LABELS: Record<MobileTab, string> = {
  inbox: "收件箱",
  starred: "已加星标",
  snoozed: "稍后处理",
  drafts: "草稿箱",
  settings: "设置",
};

export function MobileShell() {
  const accounts = useMailStore((s) => s.accounts);
  const emails = useMailStore((s) => s.emails);
  const sidebarCounts = useMailStore((s) => s.sidebarCounts);
  const accountId = useMailStore((s) => s.accountId);
  const filter = useMailStore((s) => s.filter);
  const searchQuery = useMailStore((s) => s.searchQuery);
  const selectedId = useMailStore((s) => s.selectedId);
  const syncing = useMailStore((s) => s.syncing);
  const mobileSyncRunning = useMailStore((s) => s.mobileSyncRunning);
  const theme = useMailStore((s) => s.theme);
  const accent = useMailStore((s) => s.accent);
  const hasMore = useMailStore((s) => s.hasMore);
  const loadingMore = useMailStore((s) => s.loadingMore);

  const setFolder = useMailStore((s) => s.setFolder);
  const setAccountId = useMailStore((s) => s.setAccountId);
  const setFilter = useMailStore((s) => s.setFilter);
  const setSearchQuery = useMailStore((s) => s.setSearchQuery);
  const selectEmail = useMailStore((s) => s.selectEmail);
  const toggleStar = useMailStore((s) => s.toggleStar);
  const fixAccountAuth = useMailStore((s) => s.fixAccountAuth);
  const triggerSync = useMailStore((s) => s.triggerSync);
  const cancelSync = useMailStore((s) => s.cancelSync);
  const loadMore = useMailStore((s) => s.loadMore);
  const toggleTheme = useMailStore((s) => s.toggleTheme);
  const setAccent = useMailStore((s) => s.setAccent);
  const openCompose = useMailStore((s) => s.openCompose);
  const setModal = useMailStore((s) => s.setModal);
  const showToast = useMailStore((s) => s.showToast);

  const [tab, setTab] = useState<MobileTab>("inbox");
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [detailOpen, setDetailOpen] = useState(false);

  const visibleEmails = useFilteredEmails();
  const currentAccount = accounts.find((a) => a.id === accountId);
  const authErrAccount = accounts.find(
    (a) => a.status === "auth_error" && (accountId === "all" || accountId === a.id),
  );

  const inboxUnread = sidebarCounts
    ? (accountId === "all" ? sidebarCounts.folders.inbox?.unread : sidebarCounts.accountUnread[accountId]) ?? 0
    : emails.filter((e) => e.folder === "inbox" && e.unread &&
        (accountId === "all" || e.accountId === accountId)).length;

  const isSettings = tab === "settings";
  const topTitle = isSettings
    ? "设置"
    : accountId === "all"
      ? `全部${TAB_LABELS[tab]}`
      : `${currentAccount?.name ?? ""} · ${TAB_LABELS[tab]}`;

  const handleTabSwitch = (next: MobileTab) => {
    setTab(next);
    setDetailOpen(false);
    if (next !== "settings") {
      setFolder(next as FolderId);
    }
  };

  const handleOpenMail = (id: number) => {
    selectEmail(id);
    setDetailOpen(true);
  };

  return (
    <div className="relative flex h-screen flex-col overflow-hidden bg-[var(--bg-app)] text-[var(--text-primary)]">
      {/* Top App Bar */}
      <header className="safe-top shrink-0 border-b border-[var(--border)] bg-[var(--bg-panel)]">
        <div className="flex h-[50px] items-center justify-between gap-2 px-3">
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <button
              type="button"
              onClick={() => setDrawerOpen(true)}
              aria-label="打开账号抽屉"
              className="grid h-9 w-9 shrink-0 cursor-pointer place-items-center rounded-xl text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]"
            >
              <Menu className="h-5 w-5" />
            </button>
            <h1 className="truncate text-[16px] font-bold">{topTitle}</h1>
          </div>

          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={mobileSyncRunning ? cancelSync : triggerSync}
              disabled={syncing && !mobileSyncRunning}
              title={mobileSyncRunning ? "点击取消同步" : syncing ? "同步中" : "立即增量同步"}
              className="grid h-9 w-9 cursor-pointer place-items-center rounded-xl text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
            >
              <RefreshCw className={`h-4 w-4 ${syncing ? "animate-spin text-[var(--accent)]" : ""}`} />
            </button>
            <button
              type="button"
              onClick={() => setModal("addAccount", true)}
              title="添加邮箱"
              className="grid h-9 w-9 cursor-pointer place-items-center rounded-xl text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
            >
              <Plus className="h-5 w-5" />
            </button>
          </div>
        </div>
      </header>

      {/* Search & Filter Row */}
      {!isSettings && (
        <div className="flex shrink-0 flex-col gap-2 border-b border-[var(--border)] bg-[var(--bg-panel)] px-3 py-2">
          <div className="flex items-center gap-2 rounded-xl bg-[var(--bg-subtle)] px-3 py-1.5">
            <Search className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
            <input
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={`跨 ${accounts.length} 个邮箱搜索邮件、验证码...`}
              className="w-full border-none bg-transparent text-[13px] text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="cursor-pointer text-[var(--text-muted)]"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
          <div className="flex gap-1.5 overflow-x-auto pb-0.5">
            {FILTERS.map((f) => (
              <button
                key={f.id}
                type="button"
                onClick={() => setFilter(f.id)}
                className={`shrink-0 cursor-pointer rounded-full border px-3 py-1 text-[11.5px] transition ${
                  filter === f.id
                    ? "border-[var(--accent)]/30 bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                    : "border-transparent bg-[var(--bg-subtle)] text-[var(--text-secondary)]"
                }`}
              >
                {f.label}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Auth Alert Banner */}
      {!isSettings && authErrAccount && (
        <div className="flex shrink-0 items-center justify-between gap-2 bg-[var(--warning-soft)] px-3 py-2 text-[11.5px] text-[var(--warning)]">
          <span className="flex min-w-0 items-center gap-1.5">
            <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">
              <b>{authErrAccount.name}</b> 专用密码已失效
            </span>
          </span>
          <button
            type="button"
            onClick={() => fixAccountAuth(authErrAccount.id)}
            className="shrink-0 cursor-pointer rounded-md border border-amber-500/35 bg-[var(--bg-panel)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--text-primary)]"
          >
            重连
          </button>
        </div>
      )}

      {/* Main Content */}
      <div
        className="min-h-0 flex-1 overflow-y-auto bg-[var(--bg-panel)]"
        onScroll={(ev) => {
          if (isSettings) return;
          const el = ev.currentTarget;
          if (hasMore && !loadingMore && el.scrollTop + el.clientHeight >= el.scrollHeight - 160) {
            void loadMore();
          }
        }}
      >
        {isSettings ? (
          <div className="flex flex-col gap-3 p-4 pb-8">
            <div className="rounded-xl border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5">
              <div className="mb-1.5 font-bold">📱 移动端原生引擎（Tauri v2）</div>
              <p className="text-[12px] leading-relaxed text-[var(--text-secondary)]">
                • 共享 Rust + rustls 邮件引擎（无 OpenSSL）
                <br />• OAuth2 支持 Deep Link（mailhub://）安全跳回
                <br />• 省电增量同步（无常驻后台 IDLE 耗电）
              </p>
            </div>

            <div className="rounded-xl border border-[var(--border)] bg-[var(--bg-panel)] p-3.5">
              <div className="flex items-center justify-between border-b border-[var(--border)] pb-3">
                <span className="font-semibold">外观主题</span>
                <button
                  type="button"
                  onClick={toggleTheme}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-1 text-[12px]"
                >
                  {theme === "dark" ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
                  <span>{theme === "dark" ? "浅色" : "深色"}</span>
                </button>
              </div>

              <div className="flex items-center justify-between pt-3">
                <span className="font-semibold">主题强调色</span>
                <div className="flex gap-2">
                  {ACCENTS.map((c) => (
                    <button
                      key={c}
                      type="button"
                      onClick={() => setAccent(c)}
                      className={`h-6 w-6 cursor-pointer rounded-full border-2 ${
                        accent === c ? "scale-110 border-[var(--text-primary)]" : "border-transparent"
                      }`}
                      style={{ backgroundColor: c }}
                    />
                  ))}
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setModal("settings", true)}
              className="flex w-full cursor-pointer items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-panel)] p-3.5 text-left hover:bg-[var(--bg-hover)]"
            >
              <span className="flex items-center gap-2 font-semibold">
                <SlidersHorizontal className="h-4 w-4 text-[var(--accent)]" />
                <span>高级设置（代理分流 / AI BYOK / 账号管理）</span>
              </span>
              <span className="text-[var(--text-muted)]">›</span>
            </button>

            <div className="rounded-xl border border-[var(--border)] bg-[var(--bg-panel)] p-3.5">
              <div className="mb-2 font-bold">已接入邮箱（{accounts.length}）</div>
              {accounts.map((acc) => (
                <div
                  key={acc.id}
                  className="flex items-center justify-between border-b border-[var(--border)] py-2 text-[12px] last:border-b-0"
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <span
                      className="h-2.5 w-2.5 shrink-0 rounded-full"
                      style={{ backgroundColor: acc.color }}
                    />
                    <span className="truncate font-medium">{acc.name}</span>
                  </span>
                  <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                    {acc.protocol}
                  </span>
                </div>
              ))}
            </div>
          </div>
        ) : visibleEmails.length === 0 ? (
          <div className="px-6 py-16 text-center text-[var(--text-muted)]">
            当前筛选条件下暂无邮件
          </div>
        ) : (
          <div className="pb-20">
            {visibleEmails.map((e) => {
              const acc = accounts.find((a) => a.id === e.accountId);
              return (
                <div
                  key={e.id}
                  onClick={() => handleOpenMail(e.id)}
                  className="flex cursor-pointer gap-2.5 border-b border-[var(--border)] px-3.5 py-3 active:bg-[var(--bg-hover)]"
                >
                  <div
                    className="relative grid h-9 w-9 shrink-0 place-items-center rounded-xl text-[13px] font-bold text-white"
                    style={{ backgroundColor: acc?.color ?? "#2563eb" }}
                  >
                    {e.sender.slice(0, 1)}
                    {e.unread && (
                      <span className="absolute -top-0.5 -right-0.5 h-2.5 w-2.5 rounded-full border-2 border-[var(--bg-panel)] bg-[var(--accent)]" />
                    )}
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="mb-0.5 flex items-center justify-between gap-2">
                      <span
                        className={`truncate text-[13.5px] ${
                          e.unread
                            ? "font-bold text-[var(--text-primary)]"
                            : "font-medium text-[var(--text-secondary)]"
                        }`}
                      >
                        {e.sender}
                      </span>
                      <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                        {e.time}
                      </span>
                    </div>

                    <div
                      className={`mb-0.5 truncate text-[13px] ${
                        e.unread ? "font-semibold" : "font-medium"
                      }`}
                    >
                      {e.subject}
                    </div>
                    <div className="mb-1.5 truncate text-[12px] text-[var(--text-muted)]">
                      {e.snippet}
                    </div>

                    <div className="flex items-center justify-between gap-2">
                      <span className="inline-flex max-w-[150px] items-center gap-1 truncate rounded-full bg-[var(--bg-subtle)] px-2 py-0.5 text-[10.5px] text-[var(--text-secondary)]">
                        <span
                          className="h-1.5 w-1.5 shrink-0 rounded-full"
                          style={{ backgroundColor: acc?.color ?? "#6b7280" }}
                        />
                        <span className="truncate">{acc?.name ?? "邮箱"}</span>
                      </span>

                      <div className="flex items-center gap-2">
                        {e.otp && (
                          <button
                            type="button"
                            onClick={(ev) => {
                              ev.stopPropagation();
                              navigator.clipboard?.writeText(e.otp!);
                              showToast(`已复制验证码：${e.otp}`);
                            }}
                            className="cursor-pointer rounded bg-[var(--success-soft)] px-1.5 py-0.5 font-mono text-[10.5px] font-bold text-[var(--success)]"
                          >
                            {e.otp}
                          </button>
                        )}
                        {e.attachments.length > 0 && (
                          <Paperclip className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        )}
                        <button
                          type="button"
                          onClick={(ev) => {
                            ev.stopPropagation();
                            toggleStar(e.id);
                          }}
                          className="cursor-pointer text-[var(--text-muted)]"
                        >
                          <Star
                            className={`h-4 w-4 ${
                              e.starred ? "fill-amber-400 text-amber-400" : ""
                            }`}
                          />
                        </button>
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}

            {hasMore && (
              <div className="flex justify-center py-4">
                <button
                  type="button"
                  disabled={loadingMore}
                  onClick={() => void loadMore()}
                  className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-4 py-1.5 text-[12px] text-[var(--text-secondary)] disabled:opacity-60"
                >
                  {loadingMore ? "加载中..." : "加载更多邮件"}
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      {/* Floating Compose Button */}
      {!isSettings && (!detailOpen || selectedId === null) && (
        <button
          type="button"
          onClick={() => openCompose()}
          aria-label="写邮件"
          className="fixed right-4 bottom-[74px] z-20 grid h-12 w-12 cursor-pointer place-items-center rounded-2xl bg-[var(--accent)] text-white shadow-lg active:scale-95"
        >
          <PenSquare className="h-5 w-5" />
        </button>
      )}

      {/* Bottom 5-Tab Bar */}
      <nav className="safe-bottom grid h-[58px] shrink-0 grid-cols-5 border-t border-[var(--border)] bg-[var(--bg-panel)]">
        {(
          [
            ["inbox", "收件箱", Inbox, inboxUnread],
            ["starred", "星标", Star, 0],
            ["snoozed", "稍后", Clock, 0],
            ["drafts", "草稿", FileEdit, 0],
            ["settings", "设置", Settings, 0],
          ] as [MobileTab, string, typeof Inbox, number][]
        ).map(([id, label, Icon, badge]) => {
          const active = tab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => handleTabSwitch(id)}
              className={`relative flex cursor-pointer flex-col items-center justify-center gap-0.5 text-[10.5px] ${
                active ? "font-semibold text-[var(--accent)]" : "text-[var(--text-muted)]"
              }`}
            >
              <Icon className="h-[18px] w-[18px]" />
              <span>{label}</span>
              {badge > 0 && (
                <span className="absolute top-1 right-3 grid min-w-[16px] place-items-center rounded-full bg-[var(--danger)] px-1 text-[9.5px] font-bold text-white">
                  {badge > 99 ? "99+" : badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Full-Screen Thread Detail Overlay */}
      {detailOpen && selectedId !== null && (
        <div className="safe-top safe-bottom fixed inset-0 z-30 flex flex-col bg-[var(--bg-panel)]">
          <div className="flex h-[48px] shrink-0 items-center justify-between border-b border-[var(--border)] px-3">
            <button
              type="button"
              onClick={() => setDetailOpen(false)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg px-2 py-1 text-[13.5px] font-semibold hover:bg-[var(--bg-subtle)]"
            >
              <ArrowLeft className="h-4 w-4" />
              <span>返回列表</span>
            </button>
          </div>
          <div className="flex min-h-0 flex-1 flex-col">
            <MailReader />
          </div>
        </div>
      )}

      {/* Slide-out Account Drawer */}
      {drawerOpen && (
        <div
          onClick={(e) => e.target === e.currentTarget && setDrawerOpen(false)}
          className="fixed inset-0 z-40 flex bg-slate-950/45 backdrop-blur-[1px]"
        >
          <div className="safe-top safe-bottom flex h-full w-[290px] max-w-[82vw] flex-col gap-3 overflow-y-auto bg-[var(--bg-panel)] p-3.5 shadow-2xl">
            <div className="flex items-center justify-between px-1">
              <span className="text-[15px] font-bold">MailHub · 全部账号</span>
              <button
                type="button"
                onClick={() => setDrawerOpen(false)}
                className="cursor-pointer rounded-lg p-1 text-[var(--text-muted)] hover:bg-[var(--bg-subtle)]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <button
              type="button"
              onClick={() => {
                if (accountId !== "all") setAccountId(accountId);
                setDrawerOpen(false);
              }}
              className={`flex w-full cursor-pointer items-center justify-between rounded-xl px-3 py-2.5 text-left text-[13px] ${
                accountId === "all"
                  ? "bg-[var(--bg-active)] font-semibold text-[var(--accent)]"
                  : "hover:bg-[var(--bg-subtle)]"
              }`}
            >
              <span>📥 全部统一收件箱</span>
              <span className="rounded-full bg-[var(--bg-subtle)] px-2 py-0.5 text-[11px]">
                {accounts.length}
              </span>
            </button>

            {GROUPS.map((group) => {
              const list = accounts.filter((a) => a.group === group);
              if (!list.length) return null;
              return (
                <div key={group}>
                  <div className="px-2 pb-1 text-[11px] font-bold text-[var(--text-muted)]">
                    {group} ({list.length})
                  </div>
                  <div className="flex flex-col gap-0.5">
                    {list.map((acc) => {
                      const unread = sidebarCounts
                        ? (sidebarCounts.accountUnread[acc.id] ?? 0)
                        : emails.filter(
                            (e) => e.accountId === acc.id && e.folder === "inbox" && e.unread,
                          ).length;
                      const active = accountId === acc.id;
                      return (
                        <button
                          key={acc.id}
                          type="button"
                          onClick={() => {
                            setAccountId(acc.id);
                            setDrawerOpen(false);
                          }}
                          className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl px-3 py-2 text-left ${
                            active
                              ? "bg-[var(--bg-active)] font-semibold text-[var(--accent)]"
                              : "hover:bg-[var(--bg-subtle)]"
                          }`}
                        >
                          <div className="flex min-w-0 items-center gap-2.5">
                            <span
                              className="h-2.5 w-2.5 shrink-0 rounded-full"
                              style={{ backgroundColor: acc.color }}
                            />
                            <div className="min-w-0">
                              <div className="truncate text-[13px]">{acc.name}</div>
                              <div className="truncate text-[10.5px] font-normal text-[var(--text-muted)]">
                                {acc.email}
                              </div>
                            </div>
                          </div>
                          {acc.status === "auth_error" ? (
                            <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[var(--warning)]" />
                          ) : (
                            unread > 0 && (
                              <span className="rounded-full bg-[var(--bg-subtle)] px-1.5 text-[10.5px] font-semibold">
                                {unread}
                              </span>
                            )
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}

            <button
              type="button"
              onClick={() => {
                setDrawerOpen(false);
                setModal("addAccount", true);
              }}
              className="mt-auto flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl bg-[var(--accent)] py-2.5 text-[13px] font-semibold text-white"
            >
              <Plus className="h-4 w-4" />
              <span>接入新邮箱</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
