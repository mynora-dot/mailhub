import { useEffect, useRef, useState } from "react";
import { Paperclip, Sparkles, X } from "lucide-react";
import { attachmentBytes, ipcError, isTauriRuntime, polishDraft, readAttachments } from "@/services/ipc";
import type { OutgoingAttachment } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";

export function ComposeModal() {
  const open = useMailStore((s) => s.composeOpen);
  const init = useMailStore((s) => s.composeInit);
  const accounts = useMailStore((s) => s.accounts);
  const closeCompose = useMailStore((s) => s.closeCompose);
  const saveDraft = useMailStore((s) => s.saveDraft);
  const sendMail = useMailStore((s) => s.sendMail);
  const showToast = useMailStore((s) => s.showToast);

  const [fromId, setFromId] = useState(accounts[0]?.id ?? "163");
  const [to, setTo] = useState("");
  const [cc, setCc] = useState("");
  const [bcc, setBcc] = useState("");
  const [showCcBcc, setShowCcBcc] = useState(false);
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [attachments, setAttachments] = useState<OutgoingAttachment[]>([]);
  const [reading, setReading] = useState(false);
  const [polishing, setPolishing] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const session = useRef(0);

  useEffect(() => {
    if (!open) return;
    setFromId(init?.fromId ?? useMailStore.getState().accounts[0]?.id ?? "");
    setTo(init?.to ?? "");
    setCc(init?.cc ?? "");
    setBcc(init?.bcc ?? "");
    setShowCcBcc(!!(init?.cc || init?.bcc));
    setSubject(init?.subject ?? "");
    setBody(init?.body ?? "");
    setAttachments(init?.files ?? []);
    setReading(false);
    setPolishing(false);
    return () => { session.current += 1; };
  }, [open, init]);

  if (!open) return null;

  const appendFmt = (snippet: string) => setBody((prev) => prev + snippet);

  const submit = (send: boolean) => {
    if (reading || polishing) return;
    if (send && !to.trim()) {
      showToast("请先填写收件人");
      return;
    }
    (send ? sendMail : saveDraft)({
      fromId: fromId || accounts[0]?.id || "",
      to: to.trim(),
      cc: cc.trim(),
      bcc: bcc.trim(),
      subject: subject.trim(),
      body,
      attachments: attachments.map((file) => ({
        name: file.name,
        size: `${attachmentBytes(file)} B`,
        preview: file.mimeType || "本地附件",
      })),
      files: attachments,
      editingDraftId: init?.draftId,
    });
  };

  const attachFiles = async (files: File[]) => {
    if (!files.length || reading) return;
    const version = session.current;
    setReading(true);
    try {
      const added = await readAttachments(files, attachments);
      if (session.current === version) setAttachments((previous) => [...previous, ...added]);
    } catch (error) {
      if (session.current === version) showToast(ipcError(error));
    } finally {
      if (session.current === version) setReading(false);
    }
  };

  const handlePolish = async () => {
    if (!isTauriRuntime()) {
      setBody((previous) => previous.trim()
        ? `${previous.trim()}\n\n（已由 AI 润色为更专业清晰的商务语气）`
        : "您好，附件是最新版本的方案文档，请查收并提出宝贵建议，谢谢！");
      showToast("AI 润色完成");
      return;
    }
    if (!body.trim()) { showToast("请先填写需要润色的正文"); return; }
    const version = session.current;
    setPolishing(true);
    try {
      const result = await polishDraft(body);
      if (session.current !== version) return;
      setBody((previous) => previous === body ? result : previous);
      showToast("AI 润色完成");
    } catch (error) {
      if (session.current === version) showToast(ipcError(error));
    } finally {
      if (session.current === version) setPolishing(false);
    }
  };

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && closeCompose()}
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-5 backdrop-blur-[2px]"
    >
      <div className="flex max-h-[88vh] w-full max-w-[650px] flex-col overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4.5 py-3.5 text-[14.5px] font-bold">
          <span>{init?.title ?? "撰写新邮件"}</span>
          <button
            type="button"
            onClick={closeCompose}
            className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex flex-col gap-3 overflow-y-auto px-4.5 py-4">
          <div className="grid grid-cols-[1fr_auto] items-end gap-2">
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                发件账号（多账号自由切换）
              </label>
              <select
                value={fromId || accounts[0]?.id || ""}
                onChange={(e) => setFromId(e.target.value)}
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
              >
                {accounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name} — {a.email}
                  </option>
                ))}
              </select>
            </div>
            <button
              type="button"
              onClick={() => setShowCcBcc((v) => !v)}
              className="h-[37px] cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 text-[12px] hover:bg-[var(--bg-hover)]"
            >
              抄送 / 密送
            </button>
          </div>

          <div>
            <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
              收件人
            </label>
            <input
              value={to}
              onChange={(e) => setTo(e.target.value)}
              placeholder="name@example.com，多个用逗号分隔"
              className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
            />
          </div>

          {showCcBcc && (
            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                  抄送 (CC)
                </label>
                <input
                  value={cc}
                  onChange={(e) => setCc(e.target.value)}
                  placeholder="选填"
                  className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
                />
              </div>
              <div>
                <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                  密送 (BCC)
                </label>
                <input
                  value={bcc}
                  onChange={(e) => setBcc(e.target.value)}
                  placeholder="选填"
                  className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
                />
              </div>
            </div>
          )}

          <div>
            <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
              主题
            </label>
            <input
              value={subject}
              onChange={(e) => setSubject(e.target.value)}
              placeholder="请输入邮件主题"
              className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
            />
          </div>

          <div>
            <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
              正文
            </label>
            <div className="flex flex-wrap items-center gap-1 rounded-t-lg border border-b-0 border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-1.5">
              <button
                type="button"
                onClick={() => appendFmt("**粗体**")}
                className="cursor-pointer rounded px-2 py-0.5 text-[12px] font-bold hover:bg-[var(--bg-hover)]"
              >
                B
              </button>
              <button
                type="button"
                onClick={() => appendFmt("*斜体*")}
                className="cursor-pointer rounded px-2 py-0.5 text-[12px] italic hover:bg-[var(--bg-hover)]"
              >
                I
              </button>
              <button
                type="button"
                onClick={() => appendFmt("\n- 列表项\n")}
                className="cursor-pointer rounded px-2 py-0.5 text-[12px] hover:bg-[var(--bg-hover)]"
              >
                • 列表
              </button>
              <input
                ref={fileInput}
                type="file"
                multiple
                hidden
                onChange={(e) => {
                  const files = Array.from(e.currentTarget.files ?? []);
                  e.currentTarget.value = "";
                  void attachFiles(files);
                }}
              />
              <button
                type="button"
                disabled={reading}
                onClick={() => fileInput.current?.click()}
                className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[12px] hover:bg-[var(--bg-hover)]"
              >
                <Paperclip className="h-3 w-3" />
                <span>{reading ? "读取附件中..." : "添加附件"}</span>
              </button>
              <button
                type="button"
                onClick={() => appendFmt("\n\n--\nAlex Zhang | MailHub Desktop\n")}
                className="cursor-pointer rounded px-2 py-0.5 text-[12px] hover:bg-[var(--bg-hover)]"
              >
                ✍️ 签名
              </button>
              <button
                type="button"
                disabled={polishing}
                onClick={handlePolish}
                className="ml-auto inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-0.5 text-[11.5px] font-medium text-[var(--accent)] hover:bg-[var(--bg-hover)]"
              >
                <Sparkles className="h-3 w-3" />
                <span>{polishing ? "润色中..." : "AI 润色"}</span>
              </button>
            </div>
            <textarea
              value={body}
              onChange={(e) => setBody(e.target.value)}
              rows={7}
              readOnly={polishing}
              placeholder="输入正文内容..."
              className="w-full resize-y rounded-b-lg border border-[var(--border)] bg-[var(--bg-panel)] p-2.5 text-[13px] outline-none focus:border-[var(--accent)]"
            />
          </div>

          {attachments.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {attachments.map((att, idx) => (
                <span
                  key={idx}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-subtle)] px-2.5 py-0.5 text-[11.5px]"
                >
                  📎 {att.name}
                  <button
                    type="button"
                    onClick={() =>
                      setAttachments((prev) => prev.filter((_, i) => i !== idx))
                    }
                    className="cursor-pointer font-bold text-[var(--text-muted)] hover:text-[var(--danger)]"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>

        <div className="flex justify-end gap-2 border-t border-[var(--border)] bg-[var(--bg-subtle)] px-4.5 py-3">
          <button
            type="button"
            disabled={reading || polishing}
            onClick={() => submit(false)}
            className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-1.5 text-[12px] hover:bg-[var(--bg-hover)]"
          >
            存为草稿
          </button>
          <button
            type="button"
            disabled={reading || polishing}
            onClick={() => submit(true)}
            className="cursor-pointer rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:brightness-95"
          >
            🚀 发送邮件
          </button>
        </div>
      </div>
    </div>
  );
}
