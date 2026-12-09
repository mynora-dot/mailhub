import { useState } from "react";
import {
  Archive,
  Clock,
  Code2,
  FileText,
  Forward,
  Globe,
  MailCheck,
  MailOpen,
  PenSquare,
  Reply,
  ShieldCheck,
  Sparkles,
  Star,
  Trash2,
} from "lucide-react";
import { ipcError, isTauriRuntime, runMailAi, tauriInvoke } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";

const desktop = isTauriRuntime();
const aiButton = "inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] hover:bg-[var(--bg-hover)]";

function EmailHtml({ html, dark, remote }: { html: string; dark: boolean; remote: boolean }) {
  // `html` is a Rust-sanitized fragment. This frame gets no script, same-origin,
  // form, popup or top-level navigation permissions.
  const imgSrc = remote ? "https: http:" : "'none'";
  const srcDoc = `<!doctype html><html><head><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${imgSrc}; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
    <meta name="referrer" content="no-referrer">
    <style>
      :root { color-scheme: ${dark ? "dark" : "light"}; }
      body { margin: 0; background: transparent; color: ${dark ? "#e2e8f0" : "#0f172a"};
        font: 13.5px/1.625 system-ui, sans-serif; overflow-wrap: anywhere; }
      body * { color: inherit; background-color: transparent; }
      a, a * { color: ${dark ? "#93c5fd" : "#1d4ed8"}; text-decoration: underline; }
      img { max-width: 100%; height: auto; }
      pre { white-space: pre-wrap; }
      table { max-width: 100%; }
    </style></head><body>${html}</body></html>`;
  return (
    <iframe title="隔离的邮件 HTML 正文" sandbox="" referrerPolicy="no-referrer" srcDoc={srcDoc}
      className="block w-full border-0" style={{ height: "min(300px, 40vh)" }} />
  );
}

export function MailReader() {
  const selectedId = useMailStore((s) => s.selectedId);
  return <SelectedMailReader key={selectedId} />;
}

function SelectedMailReader() {
  const accounts = useMailStore((s) => s.accounts);
  const emails = useMailStore((s) => s.emails);
  const selectedId = useMailStore((s) => s.selectedId);
  const remoteImagesLoaded = useMailStore((s) => s.remoteImagesLoaded);
  const remoteImageHtml = useMailStore((s) => s.remoteImageHtml);
  const theme = useMailStore((s) => s.theme);
  const translatedIds = useMailStore((s) => s.translatedIds);
  const moveEmail = useMailStore((s) => s.moveEmail);
  const snoozeEmail = useMailStore((s) => s.snoozeEmail);
  const toggleUnread = useMailStore((s) => s.toggleUnread);
  const toggleStar = useMailStore((s) => s.toggleStar);
  const toggleMessageCollapse = useMailStore((s) => s.toggleMessageCollapse);
  const toggleRemoteImages = useMailStore((s) => s.toggleRemoteImages);
  const toggleTranslate = useMailStore((s) => s.toggleTranslate);
  const sendQuickReply = useMailStore((s) => s.sendQuickReply);
  const openCompose = useMailStore((s) => s.openCompose);
  const openPreview = useMailStore((s) => s.openPreview);
  const showToast = useMailStore((s) => s.showToast);

  const [replyText, setReplyText] = useState("");
  const [sending, setSending] = useState(false);
  const [summary, setSummary] = useState<string | null>(null);
  const [translation, setTranslation] = useState<string | null>(null);
  const [aiBusy, setAiBusy] = useState<"summarize" | "translate" | "draft_reply" | null>(null);
  const [downloading, setDownloading] = useState(false);

  const thread = emails.find((e) => e.id === selectedId);
  if (!thread) {
    return (
      <section className="flex min-h-0 flex-col items-center justify-center bg-[var(--bg-panel)] text-[var(--text-muted)]">
        <div className="mb-2 text-3xl">📬</div>
        <div>选择一封邮件开始阅读</div>
      </section>
    );
  }

  const acc = accounts.find((a) => a.id === thread.accountId);
  const optedInHtml = remoteImageHtml?.id === thread.id ? remoteImageHtml.html : null;
  const imgLoaded = desktop ? !!optedInHtml : remoteImagesLoaded.includes(thread.id);
  const translated = desktop ? translation !== null : translatedIds.includes(thread.id);
  const stillSelected = () => useMailStore.getState().selectedId === thread.id;

  const handleReplyModal = (mode: "reply" | "forward") => {
    const last = thread.messages[thread.messages.length - 1];
    openCompose({
      title: mode === "reply" ? `回复：${thread.sender}` : `转发：${thread.subject}`,
      fromId: thread.accountId,
      replyToId: thread.id,
      to: mode === "reply" ? thread.senderEmail : "",
      subject: `${mode === "reply" ? "Re: " : "Fwd: "}${thread.subject}`,
      body: `\n\n--- 原始邮件 (${last.sender} · ${last.time}) ---\n${last.body}`,
    });
  };

  const handleAi = async (task: NonNullable<typeof aiBusy>) => {
    if (!desktop) {
      if (task === "translate") toggleTranslate(thread.id);
      if (task === "summarize") setSummary(thread.aiSummary);
      if (task === "draft_reply") {
        setReplyText(`您好 ${thread.sender}，\n\n邮件已收到，我已同步查看相关细节。明天下午 3 点准时参与评审，届时一起确认最终方案。\n\n祝好，\nAlex`);
        showToast("AI 已生成回复草稿，可修改后发送");
      }
      return;
    }
    if (aiBusy) return;
    if (task === "translate" && translated) { setTranslation(null); return; }
    setAiBusy(task);
    try {
      const result = await runMailAi(task, thread.id);
      if (!stillSelected()) return;
      if (task === "summarize") setSummary(result);
      if (task === "translate") setTranslation(result);
      if (task === "draft_reply") {
        setReplyText(result);
        showToast("AI 已生成回复草稿，可修改后发送");
      }
    } catch (error) {
      if (stillSelected()) showToast(ipcError(error));
    } finally {
      setAiBusy(null);
    }
  };

  const handleSendQuickReply = async () => {
    if (sending || aiBusy === "draft_reply") return;
    if (!replyText.trim()) {
      showToast("请输入回复内容");
      return;
    }
    setSending(true);
    try {
      if (await sendQuickReply(thread.id, replyText)) {
        setReplyText((current) => current === replyText ? "" : current);
      }
    } finally {
      setSending(false);
    }
  };

  const handleHeaders = async () => {
    const title = "原始邮件头（MIME / IMAP 调试）";
    if (desktop) {
      try {
        const content = await tauriInvoke<string>("get_message_headers", { messageId: thread.id });
        if (stillSelected()) openPreview({ title, kind: "raw", content: content || "此邮件没有原始邮件头" });
      } catch (error) {
        if (stillSelected()) showToast(ipcError(error));
      }
      return;
    }
    const last = thread.messages[thread.messages.length - 1];
    openPreview({
      title, kind: "raw",
      content: `Return-Path: <${thread.senderEmail}>\nDelivered-To: ${acc?.email ?? ""}\nX-MailHub-Provider: ${acc?.name ?? ""} (${acc?.protocol ?? ""})\nX-MailHub-Charset: UTF-8 / GB18030 (mail-parser full_encoding)\nSubject: ${thread.subject}\nDate: Wed, 09 Dec 2026 ${thread.time}:00 +0800\nMIME-Version: 1.0\nContent-Type: text/plain; charset="utf-8"\n\n${last.body}`,
    });
  };

  const handleAttachment = async (attachment: (typeof thread.attachments)[number]) => {
    if (!desktop) {
      openPreview({ title: `附件预览 — ${attachment.name}`, kind: "attachment", content: attachment.preview,
        fileName: attachment.name, fileSize: attachment.size });
      return;
    }
    if (attachment.index === undefined) { showToast("请等待附件信息加载"); return; }
    setDownloading(true);
    try {
      const { path } = await tauriInvoke<{ path: string }>("download_attachment", {
        messageId: thread.id, attachmentIndex: attachment.index,
      });
      showToast(`已保存至 ${path}`);
    } catch (error) {
      showToast(ipcError(error));
    } finally {
      setDownloading(false);
    }
  };

  return (
    <section className="flex min-h-0 flex-col bg-[var(--bg-panel)]">
      {/* Toolbar */}
      <div className="flex h-[46px] shrink-0 items-center justify-between gap-2 border-b border-[var(--border)] px-4">
        <div className="flex flex-wrap items-center gap-1.5">
          {thread.folder === "drafts" ? (
            <button
              type="button"
              onClick={() =>
                openCompose({
                  draftId: thread.id,
                  title: "编辑草稿",
                  fromId: thread.accountId,
                  to: thread.senderEmail,
                  subject: thread.subject,
                  body: thread.messages[0]?.body ?? "",
                })
              }
              className="inline-flex cursor-pointer items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 text-[11.5px] font-medium text-white hover:brightness-95"
            >
              <PenSquare className="h-3.5 w-3.5" />
              <span>继续编辑草稿</span>
            </button>
          ) : (
            <>
              <button
                type="button"
                onClick={() => moveEmail(thread.id, "archive")}
                className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
              >
                <Archive className="h-3.5 w-3.5" />
                <span>归档</span>
              </button>
              <button
                type="button"
                onClick={() => snoozeEmail(thread.id)}
                className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
              >
                <Clock className="h-3.5 w-3.5" />
                <span>稍后处理</span>
              </button>
            </>
          )}

          <button
            type="button"
            onClick={() => moveEmail(thread.id, "trash")}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
          >
            <Trash2 className="h-3.5 w-3.5" />
            <span>删除</span>
          </button>

          <button
            type="button"
            onClick={() => toggleUnread(thread.id)}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
          >
            {thread.unread ? (
              <MailCheck className="h-3.5 w-3.5" />
            ) : (
              <MailOpen className="h-3.5 w-3.5" />
            )}
            <span>{thread.unread ? "标已读" : "标未读"}</span>
          </button>

          <button
            type="button"
            onClick={() => toggleStar(thread.id)}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
          >
            <Star
              className={`h-3.5 w-3.5 ${
                thread.starred ? "fill-amber-400 text-amber-400" : ""
              }`}
            />
            <span>{thread.starred ? "已标星" : "标星"}</span>
          </button>

          <button
            type="button"
            onClick={handleHeaders}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          >
            <Code2 className="h-3.5 w-3.5" />
            <span>源码</span>
          </button>
        </div>

        <span className="inline-flex max-w-[260px] items-center gap-1.5 truncate rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-0.5 text-[11px] text-[var(--text-secondary)]">
          <span
            className="h-2 w-2 shrink-0 rounded-full"
            style={{ backgroundColor: acc?.color ?? "#6b7280" }}
          />
          <span className="truncate">
            {acc?.email} · {acc?.protocol}
          </span>
        </span>
      </div>

      {/* Scrollable Body */}
      <div className="flex-1 overflow-y-auto px-6 py-4">
        {/* Privacy Banner */}
        <div className="mb-3.5 flex items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-2 text-[11.8px] text-[var(--text-secondary)]">
          <span className="flex items-center gap-1.5">
            <ShieldCheck className="h-4 w-4 shrink-0 text-[var(--success)]" />
            <span>
              {imgLoaded
                ? "已为此邮件加载远程图片"
                : "已通过 Rust ammonia 消毒 HTML，并自动拦截远程追踪像素"}
            </span>
          </span>
          <button
            type="button"
            onClick={() => toggleRemoteImages(thread.id)}
            className="shrink-0 cursor-pointer rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
          >
            {imgLoaded ? "重新拦截" : "加载远程图片"}
          </button>
        </div>

        {/* AI Summary Card */}
        <div
          className="mb-4 rounded-[10px] border border-indigo-500/25 px-3.5 py-2.5"
          style={{
            background:
              "linear-gradient(135deg, rgba(37,99,235,0.08), rgba(99,102,241,0.08))",
          }}
        >
          <div className="mb-1 flex flex-wrap items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1 text-[11.5px] font-bold text-[var(--accent)]">
              <Sparkles className="h-3.5 w-3.5" />
              <span>本地优先 AI 助手（BYOK）</span>
            </span>
            <div className="flex items-center gap-1.5">
              {thread.otp && (
                <button
                  type="button"
                  onClick={() => {
                    navigator.clipboard?.writeText(thread.otp!);
                    showToast(`已复制验证码：${thread.otp}`);
                  }}
                  className="cursor-pointer rounded border border-green-600/30 bg-[var(--success-soft)] px-2 py-0.5 font-mono text-[11px] font-bold text-[var(--success)]"
                >
                  复制验证码 {thread.otp}
                </button>
              )}
              <button type="button" disabled={!!aiBusy}
                onClick={() => void handleAi("summarize")} className={aiButton}>
                <Sparkles className="h-3 w-3 text-[var(--accent)]" />
                <span>{aiBusy === "summarize" ? "摘要中..." : "AI 摘要"}</span>
              </button>
              <button
                type="button"
                disabled={!!aiBusy}
                onClick={() => void handleAi("translate")}
                className={aiButton}
              >
                <Globe className="h-3 w-3" />
                <span>{translated ? "查看原文" : aiBusy === "translate" ? "翻译中..." : "AI 翻译"}</span>
              </button>
              <button
                type="button"
                disabled={!!aiBusy || sending}
                onClick={() => void handleAi("draft_reply")}
                className={aiButton}
              >
                <Sparkles className="h-3 w-3 text-[var(--accent)]" />
                <span>{aiBusy === "draft_reply" ? "拟回复中..." : "AI 拟回复"}</span>
              </button>
            </div>
          </div>
          <p className="whitespace-pre-line text-[12.5px] text-[var(--text-secondary)]">
            {summary ?? (desktop ? "点击「AI 摘要」生成当前邮件的摘要。" : thread.aiSummary)}
          </p>
        </div>

        {/* Subject & Reply Actions */}
        <div className="mb-3.5 flex items-start justify-between gap-3">
          <h1 className="text-[18px] leading-snug font-bold tracking-tight">
            {thread.subject}
          </h1>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => handleReplyModal("reply")}
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
            >
              <Reply className="h-3.5 w-3.5" />
              <span>回复</span>
            </button>
            <button
              type="button"
              onClick={() => handleReplyModal("forward")}
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
            >
              <Forward className="h-3.5 w-3.5" />
              <span>转发</span>
            </button>
          </div>
        </div>

        {/* Thread Messages */}
        <div className="flex flex-col gap-3">
          {thread.messages.map((m, idx) => {
            const isCollapsed = !!m.collapsed;
            const isLast = idx === thread.messages.length - 1;
            const displayTranslation = translated && (!desktop || isLast);
            const bodyText = displayTranslation
              ? (desktop ? translation : `[AI 中文译文]\n${m.body}\n\n（浏览器演示）`)
              : m.body;
            const html = !displayTranslation && (isLast && optedInHtml ? optedInHtml : m.html);

            return (
              <div
                key={`${thread.id}-${idx}`}
                className={`overflow-hidden rounded-[10px] border border-[var(--border)] ${
                  isCollapsed
                    ? "cursor-pointer bg-[var(--bg-subtle)] hover:border-[var(--border-strong)]"
                    : "bg-[var(--bg-panel)]"
                }`}
              >
                <div
                  onClick={() => toggleMessageCollapse(thread.id, idx)}
                  className={`flex cursor-pointer items-center justify-between gap-3 px-4 py-3 ${
                    isCollapsed ? "" : "border-b border-[var(--border)]"
                  }`}
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <div
                      className="grid h-[34px] w-[34px] shrink-0 place-items-center rounded-[9px] text-[13px] font-bold text-white"
                      style={{
                        backgroundColor: idx % 2 === 0 ? (acc?.color ?? "#2563eb") : "#6366f1",
                      }}
                    >
                      {m.sender.slice(0, 1)}
                    </div>
                    <div className="min-w-0">
                      <div className="truncate text-[13px] font-bold">
                        {m.sender}{" "}
                        <span className="text-[11.5px] font-normal text-[var(--text-muted)]">
                          &lt;{m.email}&gt;
                        </span>
                      </div>
                      <div className="truncate text-[11.5px] text-[var(--text-muted)]">
                        {isCollapsed ? `${m.body.slice(0, 60)}...` : `收件人：${acc?.email ?? ""}`}
                      </div>
                    </div>
                  </div>
                  <span className="shrink-0 text-[11.5px] text-[var(--text-muted)]">
                    {m.time} {isCollapsed ? "▾ 展开" : ""}
                  </span>
                </div>

                {!isCollapsed && (
                  <div className="px-4.5 py-4">
                    <div className="max-w-[760px] text-[13.5px] leading-relaxed whitespace-pre-line">
                      {html ? <EmailHtml html={html} dark={theme === "dark"} remote={isLast && imgLoaded} /> : bodyText}
                    </div>

                    {!desktop && imgLoaded && isLast && (
                      <div className="mt-3 rounded-lg border border-dashed border-[var(--accent)] bg-[var(--accent-soft)] p-4 text-center text-[12px] text-[var(--accent)]">
                        🖼️ [已安全加载的远程 Banner 图片预览区]
                      </div>
                    )}

                    {isLast && thread.attachments.length > 0 && (
                      <div className="mt-4 flex flex-wrap gap-2">
                        {thread.attachments.map((att, ai) => (
                          <button
                            key={ai}
                            type="button"
                            disabled={downloading}
                            onClick={() => void handleAttachment(att)}
                            className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-3 py-2 text-left hover:border-[var(--accent)]"
                          >
                            <FileText className="h-4 w-4 text-[var(--accent)]" />
                            <div>
                              <div className="text-[12px] font-semibold">{att.name}</div>
                              <div className="text-[11px] text-[var(--text-muted)]">
                                {att.size} · {desktop ? "下载到本地" : "点击预览"}
                              </div>
                            </div>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* Quick Reply */}
      <div className="flex shrink-0 flex-col gap-2 border-t border-[var(--border)] bg-[var(--bg-subtle)] px-5 py-3">
        <textarea
          value={replyText}
          readOnly={aiBusy === "draft_reply"}
          onChange={(e) => setReplyText(e.target.value)}
          onKeyDown={(e) => {
            if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
              e.preventDefault();
              handleSendQuickReply();
            }
          }}
          placeholder={`快速回复 ${thread.sender}（将通过 ${acc?.email ?? ""} 发送）...`}
          className="min-h-[58px] w-full resize-none rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-2 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
        />
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11.5px] text-[var(--text-muted)]">
            快捷键 Ctrl + Enter 立即发送
          </span>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={!!aiBusy || sending}
              onClick={() => void handleAi("draft_reply")}
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
            >
              <Sparkles className="h-3 w-3 text-[var(--accent)]" />
              <span>AI 填充草稿</span>
            </button>
            <button
              type="button"
              disabled={sending || aiBusy === "draft_reply"}
              onClick={handleSendQuickReply}
              className="cursor-pointer rounded-md bg-[var(--accent)] px-3 py-1 text-[12px] font-medium text-white hover:brightness-95"
            >
              {sending ? "发送中..." : "发送回复"}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
