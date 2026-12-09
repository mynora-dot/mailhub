import { X } from "lucide-react";
import { useMailStore } from "@/store/useMailStore";

export function PreviewModal() {
  const data = useMailStore((s) => s.previewData);
  const openPreview = useMailStore((s) => s.openPreview);
  const showToast = useMailStore((s) => s.showToast);

  if (!data) return null;

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && openPreview(null)}
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-5 backdrop-blur-[2px]"
    >
      <div className="flex max-h-[85vh] w-full max-w-[600px] flex-col overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4.5 py-3.5 text-[14px] font-bold">
          <span>{data.title}</span>
          <button
            type="button"
            onClick={() => openPreview(null)}
            className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="overflow-y-auto p-4.5">
          {data.kind === "attachment" ? (
            <div className="flex flex-col gap-3">
              <div className="rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] p-3.5 text-[12.5px] leading-relaxed text-[var(--text-secondary)]">
                <div>
                  <b>文件名：</b>
                  {data.fileName}
                </div>
                <div>
                  <b>大小：</b>
                  {data.fileSize}
                </div>
                <div className="mt-2">
                  <b>内容摘要：</b>
                  {data.content}
                </div>
              </div>
              <button
                type="button"
                onClick={() => {
                  openPreview(null);
                  showToast(`已保存至本地下载目录：${data.fileName}`);
                }}
                className="w-fit cursor-pointer rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:brightness-95"
              >
                ⬇️ 下载到本地
              </button>
            </div>
          ) : (
            <pre className="overflow-auto rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] p-3 font-mono text-[11.5px] leading-relaxed">
              {data.content}
            </pre>
          )}
        </div>

        <div className="flex justify-end border-t border-[var(--border)] bg-[var(--bg-subtle)] px-4.5 py-3">
          <button
            type="button"
            onClick={() => openPreview(null)}
            className="cursor-pointer rounded-md bg-[var(--accent)] px-4 py-1.5 text-[12px] font-medium text-white"
          >
            关闭
          </button>
        </div>
      </div>
    </div>
  );
}
