import { useEffect, useRef, useState } from "react";
import { EditorContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import Image from "@tiptap/extension-image";
import Link from "@tiptap/extension-link";
import Placeholder from "@tiptap/extension-placeholder";
import Underline from "@tiptap/extension-underline";
import {
  Bold,
  Code2,
  ImagePlus,
  Italic,
  Link2,
  List,
  ListOrdered,
  Paperclip,
  Quote,
  Sparkles,
  Underline as UnderlineIcon,
  X,
} from "lucide-react";
import {
  attachmentBytes,
  ipcError,
  isTauriRuntime,
  polishDraft,
  readAttachments,
} from "@/services/ipc";
import type { InlineAttachment, OutgoingAttachment } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";

const InlineImage = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      "data-cid": {
        default: null,
        parseHTML: (element: HTMLElement) => element.getAttribute("data-cid"),
        renderHTML: (attributes: Record<string, string | null>) =>
          attributes["data-cid"] ? { "data-cid": attributes["data-cid"] } : {},
      },
    };
  },
});

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\n/g, "<br />");
}

function hydrateCidImages(html: string, inlines: InlineAttachment[]): string {
  if (!inlines.length) return html;
  const doc = new DOMParser().parseFromString(html, "text/html");
  const byCid = new Map(inlines.map((item) => [item.cid.toLowerCase(), item]));
  doc.querySelectorAll("img").forEach((img) => {
    const src = img.getAttribute("src") ?? "";
    const match = src.match(/^cid:(.+)$/i);
    const cid = match?.[1] ?? img.getAttribute("data-cid");
    if (!cid) return;
    const found = byCid.get(cid.toLowerCase());
    if (found) {
      const mime = found.mimeType || "image/png";
      img.setAttribute("src", `data:${mime};base64,${found.bytesBase64}`);
      img.setAttribute("data-cid", found.cid);
    }
  });
  return doc.body.innerHTML;
}

function serializeForMail(
  html: string,
  inlines: InlineAttachment[],
): { htmlBody: string; usedInlines: InlineAttachment[] } {
  const doc = new DOMParser().parseFromString(html, "text/html");
  const byCid = new Map(inlines.map((item) => [item.cid.toLowerCase(), item]));
  const usedCids = new Set<string>();
  doc.querySelectorAll("img").forEach((img) => {
    const cid = img.getAttribute("data-cid") ?? img.getAttribute("src")?.match(/^cid:(.+)$/i)?.[1];
    const file = cid ? byCid.get(cid.toLowerCase()) : undefined;
    img.removeAttribute("data-cid");
    if (file) {
      img.setAttribute("src", `cid:${file.cid}`);
      usedCids.add(file.cid);
    }
  });
  return {
    htmlBody: doc.body.innerHTML,
    usedInlines: inlines.filter((item) => usedCids.has(item.cid)),
  };
}

function readImageFile(file: File): Promise<InlineAttachment> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`无法读取图片 ${file.name}`));
    reader.onload = () => {
      const dataUrl = String(reader.result);
      const bytesBase64 = dataUrl.split(",", 2)[1] ?? "";
      const random = crypto.getRandomValues(new Uint8Array(16));
      const cid = `img-${Array.from(random, (byte) => byte.toString(16).padStart(2, "0")).join("")}@mailhub`;
      resolve({
        cid,
        name: file.name || `screenshot-${Date.now()}.png`,
        mimeType: file.type || "image/png",
        bytesBase64,
      });
    };
    reader.readAsDataURL(file);
  });
}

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
  const [attachments, setAttachments] = useState<OutgoingAttachment[]>([]);
  const [inlineAttachments, setInlineAttachments] = useState<InlineAttachment[]>([]);
  const [reading, setReading] = useState(false);
  const [insertingImages, setInsertingImages] = useState(false);
  const [polishing, setPolishing] = useState(false);
  const [dragging, setDragging] = useState(false);

  const fileInput = useRef<HTMLInputElement>(null);
  const imageInput = useRef<HTMLInputElement>(null);
  const session = useRef(0);
  const readingImage = useRef(false);

  const insertInlineImageFiles = async (files: File[]) => {
    if (!files.length || !editor || readingImage.current) return;
    const version = session.current;
    readingImage.current = true;
    setInsertingImages(true);
    try {
      for (const file of files) {
        if (!file.type.startsWith("image/")) continue;
        if (file.size > 8 * 1024 * 1024) {
          showToast(`图片 ${file.name} 超过 8 MiB，建议作为普通附件发送`);
          continue;
        }
        const inline = await readImageFile(file);
        if (session.current !== version) return;
        setInlineAttachments((prev) => [...prev, inline]);
        editor
          .chain()
          .focus()
          .insertContent({
            type: "image",
            attrs: {
              src: `data:${inline.mimeType || "image/png"};base64,${inline.bytesBase64}`,
              alt: inline.name,
              "data-cid": inline.cid,
            },
          })
          .run();
      }
    } catch (error) {
      if (session.current === version) showToast(ipcError(error));
    } finally {
      if (session.current === version) {
        readingImage.current = false;
        setInsertingImages(false);
      }
    }
  };

  const editor = useEditor({
    // The lazy modal can render before React commits it. Create the editor at mount.
    immediatelyRender: false,
    extensions: [
      StarterKit.configure({
        link: false,
        underline: false,
      }),
      Underline,
      Link.configure({
        openOnClick: false,
      }),
      InlineImage.configure({
        allowBase64: true,
      }),
      Placeholder.configure({
        placeholder: "输入正文内容... 支持富文本排版、直接 Ctrl+V 粘贴截图与拖拽附件",
      }),
    ],
    content: "",
    editorProps: {
      handlePaste: (_view, event) => {
        const items = Array.from(event.clipboardData?.items ?? []);
        const imageFiles = items
          .filter((item) => item.type.startsWith("image/"))
          .map((item) => item.getAsFile())
          .filter((f): f is File => f !== null);
        if (imageFiles.length > 0) {
          event.preventDefault();
          void insertInlineImageFiles(imageFiles);
          return true;
        }
        return false;
      },
    },
  });

  useEffect(() => {
    if (!open) return;
    setFromId(init?.fromId ?? useMailStore.getState().accounts[0]?.id ?? "");
    setTo(init?.to ?? "");
    setCc(init?.cc ?? "");
    setBcc(init?.bcc ?? "");
    setShowCcBcc(!!(init?.cc || init?.bcc));
    setSubject(init?.subject ?? "");
    setAttachments(init?.files ?? []);
    const restoredInlines = init?.inlineAttachments ?? [];
    setInlineAttachments(restoredInlines);
    setReading(false);
    setInsertingImages(false);
    readingImage.current = false;
    setPolishing(false);

    if (editor && !editor.isDestroyed) {
      if (init?.htmlBody) {
        editor.commands.setContent(hydrateCidImages(init.htmlBody, restoredInlines));
      } else if (init?.body) {
        editor.commands.setContent(`<p>${escapeHtml(init.body)}</p>`);
      } else {
        editor.commands.clearContent();
      }
    }

    return () => {
      session.current += 1;
    };
  }, [open, init, editor]);

  if (!open) return null;

  const submit = (send: boolean) => {
    if (reading || readingImage.current || polishing || !editor) return;
    if (send && !to.trim()) {
      showToast("请先填写收件人");
      return;
    }
    const plainBody = editor.getText();
    const rawHtml = editor.getHTML();
    const { htmlBody, usedInlines } = serializeForMail(rawHtml, inlineAttachments);
    const hasRichHtml =
      usedInlines.length > 0 ||
      /<(strong|em|u|ul|ol|blockquote|pre|a|img|h[1-6])\b/i.test(htmlBody);

    (send ? sendMail : saveDraft)({
      fromId: fromId || accounts[0]?.id || "",
      to: to.trim(),
      cc: cc.trim(),
      bcc: bcc.trim(),
      subject: subject.trim(),
      body: plainBody,
      htmlBody: hasRichHtml || plainBody.trim() ? htmlBody : null,
      attachments: attachments.map((file) => ({
        name: file.name,
        size: `${attachmentBytes(file)} B`,
        preview: file.mimeType || "本地附件",
      })),
      files: attachments,
      inlineAttachments: usedInlines,
      editingDraftId: init?.draftId,
    });
  };

  const attachFiles = async (files: File[]) => {
    if (!files.length || reading) return;
    const version = session.current;
    setReading(true);
    try {
      const added = await readAttachments(files, [...attachments, ...inlineAttachments]);
      if (session.current === version) {
        setAttachments((previous) => [...previous, ...added]);
      }
    } catch (error) {
      if (session.current === version) showToast(ipcError(error));
    } finally {
      if (session.current === version) setReading(false);
    }
  };

  const handleInsertLink = () => {
    if (!editor) return;
    const previous = editor.getAttributes("link").href as string | undefined;
    const url = window.prompt("请输入链接地址（https://...）", previous ?? "https://");
    if (url === null) return;
    if (!url.trim()) {
      editor.chain().focus().unsetLink().run();
      return;
    }
    editor.chain().focus().extendMarkRange("link").setLink({ href: url.trim() }).run();
  };

  const handlePolish = async () => {
    if (!editor) return;
    const currentText = editor.getText();
    if (!isTauriRuntime()) {
      const polished = currentText.trim()
        ? `${currentText.trim()}\n\n（已由 AI 润色为更专业清晰的商务语气）`
        : "您好，附件是最新版本的方案文档，请查收并提出宝贵建议，谢谢！";
      editor.commands.setContent(`<p>${escapeHtml(polished)}</p>`);
      showToast("AI 润色完成");
      return;
    }
    if (!currentText.trim()) {
      showToast("请先填写需要润色的正文");
      return;
    }
    const version = session.current;
    setPolishing(true);
    try {
      const result = await polishDraft(currentText);
      if (session.current !== version) return;
      editor.commands.setContent(`<p>${escapeHtml(result)}</p>`);
      showToast("AI 润色完成");
    } catch (error) {
      if (session.current === version) showToast(ipcError(error));
    } finally {
      if (session.current === version) setPolishing(false);
    }
  };

  const toolbarBtn = (active: boolean) =>
    `cursor-pointer rounded p-1.5 transition ${
      active
        ? "bg-[var(--bg-active)] text-[var(--accent)]"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && closeCompose()}
      className="fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 p-2 backdrop-blur-[2px] sm:items-center sm:p-5"
    >
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          const dropped = Array.from(e.dataTransfer.files ?? []);
          if (dropped.length) void attachFiles(dropped);
        }}
        className={`flex max-h-[90vh] w-full max-w-[700px] flex-col overflow-hidden rounded-[14px] border bg-[var(--bg-panel)] shadow-2xl ${
          dragging ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/30" : "border-[var(--border)]"
        }`}
      >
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
              正文（TipTap 富文本 · 支持直接粘贴截图）
            </label>
            <div className="flex flex-wrap items-center gap-0.5 rounded-t-lg border border-b-0 border-[var(--border)] bg-[var(--bg-subtle)] px-2 py-1.5">
              <button
                type="button"
                title="粗体"
                onClick={() => editor?.chain().focus().toggleBold().run()}
                className={toolbarBtn(!!editor?.isActive("bold"))}
              >
                <Bold className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="斜体"
                onClick={() => editor?.chain().focus().toggleItalic().run()}
                className={toolbarBtn(!!editor?.isActive("italic"))}
              >
                <Italic className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="下划线"
                onClick={() => editor?.chain().focus().toggleUnderline().run()}
                className={toolbarBtn(!!editor?.isActive("underline"))}
              >
                <UnderlineIcon className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="无序列表"
                onClick={() => editor?.chain().focus().toggleBulletList().run()}
                className={toolbarBtn(!!editor?.isActive("bulletList"))}
              >
                <List className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="有序列表"
                onClick={() => editor?.chain().focus().toggleOrderedList().run()}
                className={toolbarBtn(!!editor?.isActive("orderedList"))}
              >
                <ListOrdered className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="引用"
                onClick={() => editor?.chain().focus().toggleBlockquote().run()}
                className={toolbarBtn(!!editor?.isActive("blockquote"))}
              >
                <Quote className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="代码块"
                onClick={() => editor?.chain().focus().toggleCodeBlock().run()}
                className={toolbarBtn(!!editor?.isActive("codeBlock"))}
              >
                <Code2 className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                title="插入链接"
                onClick={handleInsertLink}
                className={toolbarBtn(!!editor?.isActive("link"))}
              >
                <Link2 className="h-3.5 w-3.5" />
              </button>

              <span className="mx-1 h-4 w-[1px] bg-[var(--border)]" />

              <button
                type="button"
                title="插入内联图片（CID）"
                disabled={insertingImages}
                onClick={() => imageInput.current?.click()}
                className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              >
                <ImagePlus className="h-3.5 w-3.5" />
                <span>插图</span>
              </button>
              <button
                type="button"
                disabled={reading}
                onClick={() => fileInput.current?.click()}
                className="inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-50"
              >
                <Paperclip className="h-3.5 w-3.5" />
                <span>{reading ? "读取中..." : "附件"}</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  editor
                    ?.chain()
                    .focus()
                    .insertContent("<p>--<br />Alex Zhang | MailHub Desktop</p>")
                    .run()
                }
                className="cursor-pointer rounded px-2 py-1 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              >
                ✍️ 签名
              </button>

              <button
                type="button"
                disabled={polishing}
                onClick={handlePolish}
                className="ml-auto inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border)] bg-[var(--bg-panel)] px-2 py-1 text-[11.5px] font-medium text-[var(--accent)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
              >
                <Sparkles className="h-3 w-3" />
                <span>{polishing ? "润色中..." : "AI 润色"}</span>
              </button>
            </div>

            <div className="tiptap-editor rounded-b-lg border border-[var(--border)] bg-[var(--bg-panel)] focus-within:border-[var(--accent)]">
              <EditorContent editor={editor} />
            </div>

            <input
              ref={fileInput}
              type="file"
              multiple
              className="hidden"
              onChange={(e) => {
                const selected = Array.from(e.target.files ?? []);
                e.target.value = "";
                void attachFiles(selected);
              }}
            />
            <input
              ref={imageInput}
              type="file"
              accept="image/*"
              multiple
              className="hidden"
              onChange={(e) => {
                const selected = Array.from(e.target.files ?? []);
                e.target.value = "";
                void insertInlineImageFiles(selected);
              }}
            />
          </div>

          {attachments.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {attachments.map((att, idx) => (
                <span
                  key={`${att.name}-${idx}`}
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

        <div className="flex items-center justify-between border-t border-[var(--border)] bg-[var(--bg-subtle)] px-4.5 py-3">
          <span className="text-[11px] text-[var(--text-muted)]">
            {inlineAttachments.length > 0
              ? `已嵌入 ${inlineAttachments.length} 张内联图片（CID）`
              : "支持拖拽文件到窗口添加附件"}
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={reading || insertingImages || polishing}
              onClick={() => submit(false)}
              className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-1.5 text-[12px] hover:bg-[var(--bg-hover)] disabled:opacity-50"
            >
              存为草稿
            </button>
            <button
              type="button"
              disabled={reading || insertingImages || polishing}
              onClick={() => submit(true)}
              className="cursor-pointer rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:brightness-95 disabled:opacity-50"
            >
              🚀 发送邮件
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
