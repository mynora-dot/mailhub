import { lazy, Suspense, useEffect } from "react";
import { Titlebar } from "@/components/Titlebar";
import { Sidebar } from "@/components/Sidebar";
import { MailList, useFilteredEmails } from "@/components/MailList";
import { MailReader } from "@/components/MailReader";
import { MobileShell } from "@/components/mobile/MobileShell";
import { useIsMobile } from "@/hooks/useIsMobile";
import { AddAccountModal } from "@/components/modals/AddAccountModal";
import { CommandPalette } from "@/components/modals/CommandPalette";
import { SettingsModal } from "@/components/modals/SettingsModal";
import { PreviewModal } from "@/components/modals/PreviewModal";
import { ShortcutsModal } from "@/components/modals/ShortcutsModal";
import { useMailStore } from "@/store/useMailStore";

const ComposeModal = lazy(() => import("@/components/modals/ComposeModal")
  .then((module) => ({ default: module.ComposeModal })));

export default function App() {
  const theme = useMailStore((s) => s.theme);
  const accent = useMailStore((s) => s.accent);
  const layout = useMailStore((s) => s.layout);
  const toast = useMailStore((s) => s.toast);
  const selectedId = useMailStore((s) => s.selectedId);
  const selectEmail = useMailStore((s) => s.selectEmail);
  const openCompose = useMailStore((s) => s.openCompose);
  const composeOpen = useMailStore((s) => s.composeOpen);
  const moveEmail = useMailStore((s) => s.moveEmail);
  const toggleStar = useMailStore((s) => s.toggleStar);
  const setModal = useMailStore((s) => s.setModal);
  const closeCompose = useMailStore((s) => s.closeCompose);
  const openPreview = useMailStore((s) => s.openPreview);

  const visibleEmails = useFilteredEmails();
  const isMobile = useIsMobile();

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.style.setProperty("--accent", accent);
  }, [accent]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = document.activeElement?.tagName;
      const inInput = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setModal("cmdPalette", true);
        return;
      }

      if (e.key === "Escape") {
        setModal("addAccount", false);
        setModal("cmdPalette", false);
        setModal("settings", false);
        setModal("shortcuts", false);
        closeCompose();
        openPreview(null);
        return;
      }

      if (inInput || (document.activeElement instanceof HTMLElement &&
          document.activeElement.isContentEditable) || composeOpen) return;

      const idx = visibleEmails.findIndex((x) => x.id === selectedId);
      const key = e.key.toLowerCase();
      if (key === "j" && visibleEmails.length) {
        selectEmail(visibleEmails[Math.min(idx + 1, visibleEmails.length - 1)].id);
      } else if (key === "k" && visibleEmails.length) {
        selectEmail(visibleEmails[Math.max(idx - 1, 0)].id);
      } else if (key === "c") {
        e.preventDefault();
        openCompose();
      } else if (key === "e" && selectedId) {
        moveEmail(selectedId, "archive");
      } else if (key === "s" && selectedId) {
        toggleStar(selectedId);
      } else if (key === "r" && selectedId) {
        const current = visibleEmails.find((x) => x.id === selectedId);
        if (current) {
          e.preventDefault();
          const last = current.messages[current.messages.length - 1];
          openCompose({
            title: `回复：${current.sender}`,
            fromId: current.accountId,
            to: current.senderEmail,
            subject: `Re: ${current.subject}`,
            body: `\n\n--- 原始邮件 (${last.sender} · ${last.time}) ---\n${last.body}`,
            replyToId: current.id,
          });
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    visibleEmails,
    selectedId,
    selectEmail,
    openCompose,
    composeOpen,
    moveEmail,
    toggleStar,
    setModal,
    closeCompose,
    openPreview,
  ]);

  return (
    <>
      {isMobile ? (
        <MobileShell />
      ) : (
        <div className="flex h-screen flex-col overflow-hidden">
          <Titlebar />

          <main
            className={`grid min-h-0 flex-1 ${
              layout === "bottom"
                ? "grid-cols-[248px_1fr] grid-rows-[46%_54%]"
                : "grid-cols-[248px_368px_1fr]"
            }`}
          >
            <div className={layout === "bottom" ? "row-span-2 min-h-0 flex flex-col" : "min-h-0 flex flex-col"}>
              <Sidebar />
            </div>
            <MailList />
            <MailReader />
          </main>
        </div>
      )}

      <AddAccountModal />
      {composeOpen && <Suspense fallback={null}><ComposeModal /></Suspense>}
      <CommandPalette />
      <SettingsModal />
      <PreviewModal />
      <ShortcutsModal />

      {toast && (
        <div className="fixed right-5 bottom-5 z-[100] rounded-lg bg-slate-900 px-3.5 py-2 text-[12.5px] text-white shadow-xl">
          {toast}
        </div>
      )}
    </>
  );
}
