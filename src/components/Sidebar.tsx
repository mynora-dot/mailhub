import {
  AlertTriangle,
  Archive,
  ChevronDown,
  ChevronRight,
  Clock,
  FileEdit,
  Inbox,
  PenSquare,
  Plus,
  Send,
  Settings,
  Star,
  Trash2,
} from "lucide-react";
import { useMailStore } from "@/store/useMailStore";
import type { AccountGroup, FolderId } from "@/types/mail";

const FOLDERS: { id: FolderId; label: string; icon: typeof Inbox }[] = [
  { id: "inbox", label: "全部收件箱", icon: Inbox },
  { id: "starred", label: "已加星标", icon: Star },
  { id: "snoozed", label: "稍后处理", icon: Clock },
  { id: "sent", label: "已发送", icon: Send },
  { id: "drafts", label: "草稿箱", icon: FileEdit },
  { id: "archive", label: "归档", icon: Archive },
  { id: "trash", label: "已删除", icon: Trash2 },
];

const GROUPS: AccountGroup[] = ["国内常用", "工作企业邮", "海外邮箱"];

export function Sidebar() {
  const accounts = useMailStore((s) => s.accounts);
  const emails = useMailStore((s) => s.emails);
  const sidebarCounts = useMailStore((s) => s.sidebarCounts);
  const folder = useMailStore((s) => s.folder);
  const accountId = useMailStore((s) => s.accountId);
  const collapsedGroups = useMailStore((s) => s.collapsedGroups);
  const setFolder = useMailStore((s) => s.setFolder);
  const setAccountId = useMailStore((s) => s.setAccountId);
  const toggleGroup = useMailStore((s) => s.toggleGroup);
  const openCompose = useMailStore((s) => s.openCompose);
  const setModal = useMailStore((s) => s.setModal);

  const getFolderCount = (id: FolderId) => {
    if (sidebarCounts) {
      const f = sidebarCounts.folders[id];
      if (!f) return 0;
      return id === "inbox" ? f.unread : f.total;
    }
    if (id === "inbox") return emails.filter((e) => e.folder === "inbox" && e.unread).length;
    if (id === "starred") return emails.filter((e) => e.starred && e.folder !== "trash").length;
    if (id === "snoozed") return emails.filter((e) => e.folder === "snoozed").length;
    if (id === "sent") return emails.filter((e) => e.folder === "sent").length;
    if (id === "drafts") return emails.filter((e) => e.folder === "drafts").length;
    return 0;
  };

  return (
    <aside className="flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto border-r border-[var(--border)] bg-[var(--bg-sidebar)] p-2.5 select-none">
      <button
        type="button"
        onClick={() => openCompose()}
        className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-[9px] bg-[var(--accent)] px-3 py-2 text-[13px] font-semibold text-white shadow-sm transition hover:brightness-95"
      >
        <PenSquare className="h-4 w-4" />
        <span>写邮件</span>
        <span className="ml-1 text-[11px] opacity-75">(C)</span>
      </button>

      <div>
        <div className="px-2 pb-1 text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
          统一视图
        </div>
        <div className="flex flex-col gap-0.5">
          {FOLDERS.map((item) => {
            const Icon = item.icon;
            const active = folder === item.id;
            const count = getFolderCount(item.id);
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setFolder(item.id)}
                className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left transition ${
                  active
                    ? "bg-[var(--bg-active)] font-semibold text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                }`}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="truncate">{item.label}</span>
                </span>
                {count > 0 && (
                  <span
                    className={`rounded-full px-1.5 text-[10.5px] font-semibold ${
                      active
                        ? "bg-[var(--accent)] text-white"
                        : "border border-[var(--border)] bg-[var(--bg-panel)] text-[var(--text-secondary)]"
                    }`}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      <div className="flex flex-col gap-2.5">
        {GROUPS.map((group) => {
          const groupAccounts = accounts.filter((a) => a.group === group);
          if (!groupAccounts.length) return null;
          const isCollapsed = collapsedGroups.includes(group);

          return (
            <div key={group}>
              <button
                type="button"
                onClick={() => toggleGroup(group)}
                className="flex w-full cursor-pointer items-center gap-1 px-2 pb-1 text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase hover:text-[var(--text-primary)]"
              >
                {isCollapsed ? (
                  <ChevronRight className="h-3 w-3" />
                ) : (
                  <ChevronDown className="h-3 w-3" />
                )}
                <span>
                  {group} ({groupAccounts.length})
                </span>
              </button>

              {!isCollapsed && (
                <div className="flex flex-col gap-0.5">
                  {groupAccounts.map((acc) => {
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
                        onClick={() => setAccountId(acc.id)}
                        className={`flex w-full cursor-pointer items-center justify-between gap-1.5 rounded-lg px-2.5 py-1.5 text-left transition ${
                          active
                            ? "bg-[var(--bg-active)] font-semibold text-[var(--accent)]"
                            : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className="h-2.5 w-2.5 shrink-0 rounded-full"
                            style={{ backgroundColor: acc.color }}
                          />
                          <div className="min-w-0">
                            <div className="truncate text-[12.5px] leading-tight">
                              {acc.name}
                            </div>
                            <div className="truncate text-[10.5px] font-normal text-[var(--text-muted)]">
                              {acc.email}
                            </div>
                          </div>
                        </div>

                        {acc.status === "auth_error" ? (
                          <span
                            title="授权已过期，点击重新验证"
                            className="shrink-0 rounded-full bg-[var(--warning-soft)] p-1 text-[var(--warning)]"
                          >
                            <AlertTriangle className="h-3 w-3" />
                          </span>
                        ) : (
                          unread > 0 && (
                            <span
                              className={`shrink-0 rounded-full px-1.5 text-[10.5px] font-semibold ${
                                active
                                  ? "bg-[var(--accent)] text-white"
                                  : "border border-[var(--border)] bg-[var(--bg-panel)] text-[var(--text-secondary)]"
                              }`}
                            >
                              {unread}
                            </span>
                          )
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          );
        })}
      </div>

      <div className="mt-auto flex gap-1.5 border-t border-[var(--border)] pt-2.5">
        <button
          type="button"
          onClick={() => setModal("addAccount", true)}
          className="inline-flex flex-1 cursor-pointer items-center justify-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1.5 text-[11.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
        >
          <Plus className="h-3.5 w-3.5" />
          <span>接入邮箱</span>
        </button>
        <button
          type="button"
          onClick={() => setModal("settings", true)}
          className="inline-flex cursor-pointer items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1.5 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
        >
          <Settings className="h-3.5 w-3.5" />
        </button>
      </div>
    </aside>
  );
}
