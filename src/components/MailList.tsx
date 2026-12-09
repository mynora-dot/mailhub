import { AlertTriangle, CheckSquare, ListFilter, Paperclip, Star } from "lucide-react";
import { useMemo } from "react";
import { isTauriRuntime } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";
import type { FolderId, MailFilter, MailThread } from "@/types/mail";

const FOLDER_LABELS: Record<FolderId, string> = {
  inbox: "收件箱",
  starred: "已加星标",
  snoozed: "稍后处理",
  sent: "已发送",
  drafts: "草稿箱",
  archive: "归档",
  trash: "已删除",
};

const FILTERS: { id: MailFilter; label: string }[] = [
  { id: "all", label: "全部" },
  { id: "unread", label: "未读" },
  { id: "otp", label: "验证码" },
  { id: "attachment", label: "含附件" },
];

export function useFilteredEmails(): MailThread[] {
  const emails = useMailStore((s) => s.emails);
  const folder = useMailStore((s) => s.folder);
  const accountId = useMailStore((s) => s.accountId);
  const filter = useMailStore((s) => s.filter);
  const searchQuery = useMailStore((s) => s.searchQuery);

  return useMemo(() => {
    // Native pagination already searched the complete FTS index, including
    // fields that are unavailable in the first-page summaries.
    const q = isTauriRuntime() ? "" : searchQuery.trim().toLowerCase();
    return emails.filter((e) => {
      if (folder === "starred") {
        if (!e.starred || e.folder === "trash") return false;
      } else if (e.folder !== folder) {
        return false;
      }
      if (accountId !== "all" && e.accountId !== accountId) return false;
      if (filter === "unread" && !e.unread) return false;
      if (filter === "otp" && !e.otp) return false;
      if (filter === "attachment" && e.attachments.length === 0) return false;
      if (!q) return true;
      const hay = `${e.sender} ${e.senderEmail} ${e.subject} ${e.snippet} ${e.otp ?? ""} ${e.messages
        .map((m) => m.body)
        .join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  }, [accountId, emails, filter, folder, searchQuery]);
}

export function MailList() {
  const accounts = useMailStore((s) => s.accounts);
  const folder = useMailStore((s) => s.folder);
  const accountId = useMailStore((s) => s.accountId);
  const filter = useMailStore((s) => s.filter);
  const selectedId = useMailStore((s) => s.selectedId);
  const checkedIds = useMailStore((s) => s.checkedIds);
  const density = useMailStore((s) => s.density);
  const setFilter = useMailStore((s) => s.setFilter);
  const selectEmail = useMailStore((s) => s.selectEmail);
  const toggleCheck = useMailStore((s) => s.toggleCheck);
  const toggleSelectAll = useMailStore((s) => s.toggleSelectAll);
  const clearSelection = useMailStore((s) => s.clearSelection);
  const batchAction = useMailStore((s) => s.batchAction);
  const toggleStar = useMailStore((s) => s.toggleStar);
  const toggleDensity = useMailStore((s) => s.toggleDensity);
  const fixAccountAuth = useMailStore((s) => s.fixAccountAuth);
  const showToast = useMailStore((s) => s.showToast);
  const totalCount = useMailStore((s) => s.totalCount);
  const hasMore = useMailStore((s) => s.hasMore);
  const loadingMore = useMailStore((s) => s.loadingMore);
  const loadMore = useMailStore((s) => s.loadMore);

  const visibleEmails = useFilteredEmails();
  const currentAccount = accounts.find((a) => a.id === accountId);
  const authErrAccount = accounts.find(
    (a) => a.status === "auth_error" && (accountId === "all" || accountId === a.id),
  );

  const title =
    accountId === "all"
      ? `全部${FOLDER_LABELS[folder]}`
      : `${currentAccount?.name ?? ""} · ${FOLDER_LABELS[folder]}`;

  return (
    <section className="flex min-h-0 flex-col border-r border-[var(--border)] bg-[var(--bg-panel)]">
      {authErrAccount && (
        <div className="flex items-center justify-between gap-2 border-b border-amber-500/25 bg-[var(--warning-soft)] px-3 py-2 text-[11.5px] text-[var(--warning)]">
          <span className="flex items-center gap-1.5 truncate">
            <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">
              <b>{authErrAccount.name}</b>（{authErrAccount.email}）专用密码已失效
            </span>
          </span>
          <button
            type="button"
            onClick={() => fixAccountAuth(authErrAccount.id)}
            className="shrink-0 cursor-pointer rounded border border-amber-500/35 bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          >
            重新验证
          </button>
        </div>
      )}

      <div className="flex shrink-0 flex-col gap-2 border-b border-[var(--border)] px-3.5 py-2.5">
        <div className="flex items-center justify-between gap-2">
          <h2 className="truncate text-[14.5px] font-bold">{title}</h2>
          <div className="flex items-center gap-1.5">
            <span className="text-[11.5px] text-[var(--text-muted)]">
              {filter === "all" && totalCount > visibleEmails.length
                ? `${visibleEmails.length} / ${totalCount} 封`
                : `${visibleEmails.length} 封`}
            </span>
            <button
              type="button"
              onClick={() => toggleSelectAll(visibleEmails.map((e) => e.id))}
              title="全选 / 取消全选"
              className="cursor-pointer rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            >
              <CheckSquare className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={toggleDensity}
              title="切换舒适 / 紧凑视图"
              className="cursor-pointer rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            >
              <ListFilter className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => setFilter(f.id)}
              className={`cursor-pointer rounded-full border px-2.5 py-0.5 text-[11.5px] transition ${
                filter === f.id
                  ? "border-[var(--accent)]/30 bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                  : "border-transparent bg-[var(--bg-subtle)] text-[var(--text-secondary)] hover:border-[var(--border-strong)]"
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {checkedIds.length > 0 && (
        <div className="flex items-center justify-between gap-2 border-b border-[var(--accent)]/20 bg-[var(--accent-soft)] px-3.5 py-1.5 text-[12px] font-semibold text-[var(--accent)]">
          <span>已选 {checkedIds.length} 封</span>
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => batchAction("read")}
              className="cursor-pointer rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            >
              标为已读
            </button>
            <button
              type="button"
              onClick={() => batchAction("archive")}
              className="cursor-pointer rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
            >
              归档
            </button>
            <button
              type="button"
              onClick={() => batchAction("trash")}
              className="cursor-pointer rounded border border-red-500/30 bg-[var(--danger-soft)] px-2 py-0.5 text-[11px] text-[var(--danger)]"
            >
              删除
            </button>
            <button
              type="button"
              onClick={clearSelection}
              className="cursor-pointer px-1.5 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              取消
            </button>
          </div>
        </div>
      )}

      <div
        className="flex-1 overflow-y-auto"
        onScroll={(ev) => {
          const el = ev.currentTarget;
          if (hasMore && !loadingMore && el.scrollTop + el.clientHeight >= el.scrollHeight - 160) {
            void loadMore();
          }
        }}
      >
        {visibleEmails.length === 0 ? (
          <div className="px-5 py-14 text-center text-[var(--text-muted)]">
            当前筛选条件下暂无邮件
          </div>
        ) : (
          visibleEmails.map((e) => {
            const acc = accounts.find((a) => a.id === e.accountId);
            const selected = e.id === selectedId;
            const checked = checkedIds.includes(e.id);
            const padY = density === "compact" ? "py-2" : "py-3";

            return (
              <div
                key={e.id}
                onClick={() => selectEmail(e.id)}
                className={`relative flex cursor-pointer items-start gap-2.5 border-b border-[var(--border)] px-3.5 ${padY} transition ${
                  selected ? "bg-[var(--bg-active)]" : "hover:bg-[var(--bg-hover)]"
                }`}
              >
                {e.unread && (
                  <span className="absolute top-4 left-1.5 h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                )}

                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => toggleCheck(e.id)}
                  onClick={(ev) => ev.stopPropagation()}
                  className="mt-1 shrink-0 cursor-pointer accent-[var(--accent)]"
                />

                <div className="min-w-0 flex-1">
                  <div className="mb-0.5 flex items-center justify-between gap-2">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <span
                        className={`truncate text-[13px] ${
                          e.unread
                            ? "font-bold text-[var(--text-primary)]"
                            : "font-medium text-[var(--text-secondary)]"
                        }`}
                      >
                        {e.sender}
                      </span>
                      {e.messages.length > 1 && (
                        <span className="rounded border border-[var(--border)] bg-[var(--bg-subtle)] px-1 text-[10px] font-semibold text-[var(--text-muted)]">
                          {e.messages.length}
                        </span>
                      )}
                      {e.attachments.length > 0 && (
                        <Paperclip className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                      )}
                    </div>
                    <span className="shrink-0 text-[11px] text-[var(--text-muted)]">
                      {e.time}
                    </span>
                  </div>

                  <div
                    className={`mb-0.5 truncate text-[12.5px] ${
                      e.unread ? "font-semibold" : "font-medium"
                    }`}
                  >
                    {e.subject}
                  </div>

                  <div
                    className={`mb-1.5 text-[11.8px] text-[var(--text-muted)] ${
                      density === "compact" ? "line-clamp-1" : "line-clamp-2"
                    }`}
                  >
                    {e.snippet}
                  </div>

                  <div className="flex items-center justify-between gap-1.5">
                    <span className="inline-flex max-w-[160px] items-center gap-1.5 truncate rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-0.5 text-[10.5px] text-[var(--text-secondary)]">
                      <span
                        className="h-2 w-2 shrink-0 rounded-full"
                        style={{ backgroundColor: acc?.color ?? "#6b7280" }}
                      />
                      <span className="truncate">{acc?.name ?? "邮箱"}</span>
                    </span>

                    <div className="flex items-center gap-1.5">
                      {e.snoozedUntil && (
                        <span className="rounded bg-[var(--warning-soft)] px-1.5 py-0.5 text-[10.5px] text-[var(--warning)]">
                          ⏰ {e.snoozedUntil}
                        </span>
                      )}
                      {e.otp && (
                        <button
                          type="button"
                          onClick={(ev) => {
                            ev.stopPropagation();
                            navigator.clipboard?.writeText(e.otp!);
                            showToast(`已复制验证码：${e.otp}`);
                          }}
                          className="cursor-pointer rounded border border-green-600/30 bg-[var(--success-soft)] px-1.5 py-0.5 font-mono text-[10.5px] font-bold text-[var(--success)]"
                        >
                          {e.otp}
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={(ev) => {
                          ev.stopPropagation();
                          toggleStar(e.id);
                        }}
                        className="cursor-pointer text-[var(--text-muted)] hover:text-amber-500"
                      >
                        <Star
                          className={`h-3.5 w-3.5 ${
                            e.starred ? "fill-amber-400 text-amber-400" : ""
                          }`}
                        />
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            );
          })
        )}
        {hasMore && (
          <div className="flex justify-center py-3">
            <button
              type="button"
              disabled={loadingMore}
              onClick={() => void loadMore()}
              className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg-subtle)] px-3.5 py-1.5 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-60"
            >
              {loadingMore ? "正在加载更多邮件..." : "加载更多邮件"}
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
