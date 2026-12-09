/// <reference types="vite/client" />

import { create } from "zustand";
import { INITIAL_ACCOUNTS, INITIAL_EMAILS } from "@/data/mockData";
import {
  addDesktopAccount, AI_PRESETS, cancelMobileSync, completeMobileOAuth,
  getAppPreferences, getSidebarCounts, ipcError, isTauriRuntime, listenMailEvents,
  listenMobileDeepLink, listMessagesPaged, saveAppPreferences, searchEmailsPaged,
  syncMobileIncremental, tauriInvoke,
} from "@/services/ipc";
import { isMobilePlatform } from "@/hooks/useIsMobile";
import type {
  AccountChanges, AppPreferences, AttachmentMeta, ConnectedAccount, InlineAttachment,
  MessageSummary, MessageThread, OutgoingAttachment, OutgoingMail, SidebarCounts, SyncResult,
} from "@/services/ipc";
import type {
  AccountGroup,
  ComposeDraftInit,
  FolderId,
  MailAccount,
  MailAttachment,
  MailFilter,
  MailThread,
  PreviewModalData,
  ThreadMessage,
} from "@/types/mail";

type ReaderThread = Omit<MailThread, "messages" | "attachments"> & {
  messages: (ThreadMessage & { html?: string | null })[];
  attachments: (MailAttachment & { index?: number })[];
};

type ComposeInit = ComposeDraftInit & Pick<OutgoingMail, "cc" | "bcc" | "replyToId" | "inReplyTo" | "references"> & {
  htmlBody?: string | null;
  files?: OutgoingAttachment[];
  inlineAttachments?: InlineAttachment[];
};

interface ComposePayload {
  fromId: string;
  to: string;
  cc?: string;
  bcc?: string;
  subject: string;
  body: string;
  htmlBody?: string | null;
  attachments: MailAttachment[];
  files?: OutgoingAttachment[];
  inlineAttachments?: InlineAttachment[];
  editingDraftId?: number | null;
}

interface MailState {
  accounts: ConnectedAccount[];
  emails: ReaderThread[];
  folder: FolderId;
  accountId: string;
  filter: MailFilter;
  searchQuery: string;
  selectedId: number | null;
  checkedIds: number[];
  collapsedGroups: AccountGroup[];
  remoteImagesLoaded: number[];
  remoteImageHtml: { id: number; html: string } | null;
  translatedIds: number[];
  syncing: boolean;
  theme: "light" | "dark";
  accent: string;
  density: "comfortable" | "compact";
  layout: "right" | "bottom";
  proxyUrl: string;
  aiProvider: string;
  appPrefs: AppPreferences;
  sidebarCounts: SidebarCounts | null;
  mobileSyncRunning: boolean;
  totalCount: number;
  hasMore: boolean;
  loadingMore: boolean;
  toast: string | null;

  // Modals
  addAccountOpen: boolean;
  accountForm: { id: string; mode: "reauth" | "edit" } | null;
  composeOpen: boolean;
  composeInit: ComposeInit | null;
  cmdPaletteOpen: boolean;
  settingsOpen: boolean;
  shortcutsOpen: boolean;
  previewData: PreviewModalData | null;

  // Actions
  setFolder: (folder: FolderId) => void;
  setAccountId: (accountId: string) => void;
  setFilter: (filter: MailFilter) => void;
  setSearchQuery: (q: string) => void;
  selectEmail: (id: number) => void;
  toggleCheck: (id: number) => void;
  toggleSelectAll: (visibleIds: number[]) => void;
  clearSelection: () => void;
  batchAction: (action: "read" | "archive" | "trash") => void;
  moveEmail: (id: number, target: FolderId) => void;
  snoozeEmail: (id: number) => void;
  toggleStar: (id: number) => void;
  toggleUnread: (id: number) => void;
  toggleGroup: (group: AccountGroup) => void;
  toggleMessageCollapse: (threadId: number, index: number) => void;
  toggleRemoteImages: (id: number) => void;
  toggleTranslate: (id: number) => void;
  sendQuickReply: (threadId: number, text: string) => Promise<boolean>;
  markAllRead: () => void;

  // Accounts
  addAccount: (account: MailAccount, setupId?: string | null) => Promise<boolean>;
  removeAccount: (id: string) => void;
  fixAccountAuth: (id: string) => void;
  editAccount: (id: string) => void;
  reauthAccount: (id: string, password?: string) => Promise<void>;
  updateAccount: (id: string, changes: AccountChanges) => Promise<void>;
  setAccountProxy: (id: string, enabled: boolean) => Promise<void>;
  triggerSync: () => void;
  cancelSync: () => void;

  // Compose & Drafts
  openCompose: (init?: ComposeInit) => void;
  closeCompose: () => void;
  saveDraft: (payload: ComposePayload) => void;
  sendMail: (payload: ComposePayload) => void;

  // UI & Preferences
  toggleTheme: () => void;
  setAccent: (accent: string) => void;
  toggleDensity: () => void;
  toggleLayout: () => void;
  setProxyUrl: (url: string) => Promise<void>;
  setAppPreferences: (patch: Partial<AppPreferences>) => Promise<void>;
  loadMore: () => Promise<void>;
  setAiProvider: (provider: string) => void;
  setModal: (
    modal: "addAccount" | "cmdPalette" | "settings" | "shortcuts",
    open: boolean,
  ) => void;
  openPreview: (data: PreviewModalData | null) => void;
  showToast: (msg: string) => void;
}

let toastTimer: number | undefined;
const previewDrafts = new Map<number, ComposeInit>();
const desktop = isTauriRuntime();

export const useMailStore = create<MailState>((set, get) => ({
  accounts: desktop ? [] : INITIAL_ACCOUNTS,
  emails: desktop ? [] : INITIAL_EMAILS,
  folder: "inbox",
  accountId: "all",
  filter: "all",
  searchQuery: "",
  selectedId: desktop ? null : 2,
  checkedIds: [],
  collapsedGroups: [],
  remoteImagesLoaded: [],
  remoteImageHtml: null,
  translatedIds: [],
  syncing: false,
  theme: "light",
  accent: "#2563eb",
  density: "comfortable",
  layout: "right",
  proxyUrl: "http://127.0.0.1:7890",
  aiProvider: AI_PRESETS.deepseek.label,
  appPrefs: { closeToTray: false, notificationsEnabled: true },
  sidebarCounts: null,
  mobileSyncRunning: false,
  totalCount: desktop ? 0 : INITIAL_EMAILS.length,
  hasMore: false,
  loadingMore: false,
  toast: null,

  addAccountOpen: false,
  accountForm: null,
  composeOpen: false,
  composeInit: null,
  cmdPaletteOpen: false,
  settingsOpen: false,
  shortcutsOpen: false,
  previewData: null,

  setFolder: (folder) => set({ folder, checkedIds: [] }),
  setAccountId: (id) =>
    set((s) => ({
      accountId: s.accountId === id ? "all" : id,
      checkedIds: [],
    })),
  setFilter: (filter) => set({ filter }),
  setSearchQuery: (searchQuery) => set({ searchQuery }),

  selectEmail: (id) =>
    set((s) => ({
      selectedId: id,
      emails: s.emails.map((e) => (e.id === id ? { ...e, unread: false } : e)),
    })),

  toggleCheck: (id) =>
    set((s) => ({
      checkedIds: s.checkedIds.includes(id)
        ? s.checkedIds.filter((x) => x !== id)
        : [...s.checkedIds, id],
    })),

  toggleSelectAll: (visibleIds) =>
    set((s) => ({
      checkedIds:
        s.checkedIds.length === visibleIds.length && visibleIds.length > 0
          ? []
          : visibleIds,
    })),

  clearSelection: () => set({ checkedIds: [] }),

  batchAction: (action) => {
    const count = get().checkedIds.length;
    if (!count) return;
    set((s) => ({
      emails: s.emails.map((e) => {
        if (!s.checkedIds.includes(e.id)) return e;
        if (action === "read") return { ...e, unread: false };
        if (action === "archive") return { ...e, folder: "archive" };
        return { ...e, folder: "trash" };
      }),
      checkedIds: [],
    }));
    get().showToast(`已批量处理 ${count} 封邮件`);
  },

  moveEmail: (id, target) => {
    set((s) => ({
      emails: s.emails.map((e) => (e.id === id ? { ...e, folder: target } : e)),
      selectedId: s.selectedId === id ? null : s.selectedId,
    }));
    get().showToast(target === "archive" ? "已归档邮件" : "已移至已删除");
  },

  snoozeEmail: (id) => {
    set((s) => ({
      emails: s.emails.map((e) =>
        e.id === id ? { ...e, folder: "snoozed", snoozedUntil: "明天 09:00" } : e,
      ),
      selectedId: s.selectedId === id ? null : s.selectedId,
    }));
    get().showToast("已加入「稍后处理」，明天 09:00 提醒");
  },

  toggleStar: (id) =>
    set((s) => ({
      emails: s.emails.map((e) => (e.id === id ? { ...e, starred: !e.starred } : e)),
    })),

  toggleUnread: (id) =>
    set((s) => ({
      emails: s.emails.map((e) => (e.id === id ? { ...e, unread: !e.unread } : e)),
    })),

  toggleGroup: (group) =>
    set((s) => ({
      collapsedGroups: s.collapsedGroups.includes(group)
        ? s.collapsedGroups.filter((g) => g !== group)
        : [...s.collapsedGroups, group],
    })),

  toggleMessageCollapse: (threadId, index) =>
    set((s) => ({
      emails: s.emails.map((e) => {
        if (e.id !== threadId) return e;
        return {
          ...e,
          messages: e.messages.map((m, idx) =>
            idx === index ? { ...m, collapsed: !m.collapsed } : m,
          ),
        };
      }),
    })),

  toggleRemoteImages: (id) =>
    set((s) => ({
      remoteImagesLoaded: s.remoteImagesLoaded.includes(id)
        ? s.remoteImagesLoaded.filter((x) => x !== id)
        : [...s.remoteImagesLoaded, id],
    })),

  toggleTranslate: (id) =>
    set((s) => ({
      translatedIds: s.translatedIds.includes(id)
        ? s.translatedIds.filter((x) => x !== id)
        : [...s.translatedIds, id],
    })),

  sendQuickReply: async (threadId, text) => {
    const trimmed = text.trim();
    if (!trimmed) return false;
    const thread = get().emails.find((e) => e.id === threadId);
    if (!thread) return false;
    const acc = get().accounts.find((a) => a.id === thread.accountId);
    set((s) => ({
      emails: s.emails.map((e) => {
        if (e.id !== threadId) return e;
        return {
          ...e,
          time: "刚刚",
          snippet: trimmed,
          messages: [
            ...e.messages.map((m) => ({ ...m, collapsed: true })),
            {
              sender: "Alex（我）",
              email: acc?.email ?? "me@mailhub.example",
              time: "刚刚",
              body: trimmed,
            },
          ],
        };
      }),
    }));
    get().showToast(`已通过 ${acc?.email ?? "SMTP"} 发送回复`);
    return true;
  },

  markAllRead: () => {
    set((s) => ({
      emails: s.emails.map((e) => ({ ...e, unread: false })),
    }));
    get().showToast("已将所有邮件标为已读");
  },

  addAccount: async (account) => {
    set((s) => ({ accounts: [...s.accounts, account] }));
    get().showToast(`已成功接入 ${account.name}（${account.email}）`);
    return true;
  },

  removeAccount: (id) => {
    if (get().accounts.length <= 1) {
      get().showToast("至少保留一个邮箱账号");
      return;
    }
    set((s) => ({
      accounts: s.accounts.filter((a) => a.id !== id),
      accountId: s.accountId === id ? "all" : s.accountId,
    }));
    get().showToast("已移除该邮箱账号");
  },

  fixAccountAuth: (id) => {
    void get().reauthAccount(id);
  },

  editAccount: (id) => set({ accountForm: { id, mode: "edit" }, addAccountOpen: true, settingsOpen: false }),

  reauthAccount: async (id) => {
    const acc = get().accounts.find((a) => a.id === id);
    set((s) => ({
      accounts: s.accounts.map((a) => (a.id === id ? { ...a, status: "ok" } : a)),
    }));
    get().showToast(`${acc?.name ?? "邮箱"} 重新授权成功，已恢复同步`);
  },

  updateAccount: async (id, changes) =>
    set((s) => ({ accounts: s.accounts.map((a) => a.id === id ? { ...a, ...changes } : a) })),

  setAccountProxy: (id, enabled) => get().updateAccount(id, { useProxy: enabled }),

  triggerSync: () => {
    if (get().syncing) return;
    set({ syncing: true });
    window.setTimeout(() => {
      const exists = get().emails.some((e) => e.id === 99);
      if (!exists) {
        set((s) => ({
          syncing: false,
          emails: [
            {
              id: 99,
              accountId: "qq",
              folder: "inbox",
              sender: "腾讯云通知",
              senderEmail: "notice@cloud.tencent.example",
              subject: "【腾讯云】域名 SSL 证书自动续签成功通知",
              snippet: "您的域名 aliyun.example 的免费 SSL 证书已完成自动续签，有效期至 2027-03-09。",
              time: "刚刚",
              unread: true,
              starred: false,
              otp: null,
              snoozedUntil: null,
              aiSummary: "aliyun.example 域名 SSL 证书已自动续签成功，无需人工操作。",
              attachments: [],
              messages: [
                {
                  sender: "腾讯云通知",
                  email: "notice@cloud.tencent.example",
                  time: "刚刚",
                  body: "您好，\n\n您的域名 aliyun.example 的 SSL 证书已自动续签并部署完成，有效期至 2027-03-09。",
                },
              ],
            },
            ...s.emails,
          ],
        }));
        get().showToast("同步完成：QQ 邮箱收到 1 封新邮件");
      } else {
        set({ syncing: false });
        get().showToast("所有账号已是最新状态");
      }
    }, 700);
  },

  cancelSync: () => set({ syncing: false }),

  openCompose: (init) => set({
    composeOpen: true,
    composeInit: init?.draftId != null ? { ...init, ...previewDrafts.get(init.draftId) } : init ?? null,
  }),
  closeCompose: () => set({ composeOpen: false, composeInit: null }),

  saveDraft: ({ fromId, to, cc, bcc, subject, body, htmlBody, attachments, files, inlineAttachments, editingDraftId }) => {
    const acc = get().accounts.find((a) => a.id === fromId);
    const id = editingDraftId ?? Date.now();
    previewDrafts.set(id, {
      draftId: id, fromId, to, cc, bcc, subject, body, htmlBody, files, inlineAttachments,
    });
    const newDraft: MailThread = {
      id,
      accountId: fromId,
      folder: "drafts",
      sender: `草稿 · ${to || "未填收件人"}`,
      senderEmail: to || "",
      subject: subject || "（无主题草稿）",
      snippet: body.slice(0, 60) || "空草稿",
      time: "刚刚",
      unread: false,
      starred: false,
      otp: null,
      snoozedUntil: null,
      aiSummary: "本地保存的邮件草稿。",
      attachments,
      messages: [
        {
          sender: "Alex（我）",
          email: acc?.email ?? "",
          time: "刚刚保存",
          body,
        },
      ],
    };
    set((s) => ({
      composeOpen: false,
      composeInit: null,
      emails: [
        newDraft,
        ...s.emails.filter((e) => (editingDraftId ? e.id !== editingDraftId : true)),
      ],
    }));
    get().showToast("已保存至「草稿箱」");
  },

  sendMail: ({ fromId, to, subject, body, attachments, editingDraftId }) => {
    const acc = get().accounts.find((a) => a.id === fromId);
    if (editingDraftId != null) previewDrafts.delete(editingDraftId);
    const sentMail: MailThread = {
      id: Date.now(),
      accountId: fromId,
      folder: "sent",
      sender: `发给：${to}`,
      senderEmail: to,
      subject: subject || "（无主题）",
      snippet: body.slice(0, 60),
      time: "刚刚",
      unread: false,
      starred: false,
      otp: null,
      snoozedUntil: null,
      aiSummary: `已通过 ${acc?.email ?? ""} 发送至 ${to}。`,
      attachments,
      messages: [
        {
          sender: "Alex（我）",
          email: acc?.email ?? "",
          time: "刚刚",
          body,
        },
      ],
    };
    set((s) => ({
      composeOpen: false,
      composeInit: null,
      emails: [
        sentMail,
        ...s.emails.filter((e) => (editingDraftId ? e.id !== editingDraftId : true)),
      ],
    }));
    get().showToast(`邮件已通过 ${acc?.name ?? "SMTP"} 发送`);
  },

  toggleTheme: () =>
    set((s) => ({ theme: s.theme === "light" ? "dark" : "light" })),
  setAccent: (accent) => set({ accent }),
  toggleDensity: () => {
    const next = get().density === "comfortable" ? "compact" : "comfortable";
    set({ density: next });
    get().showToast(`已切换为${next === "compact" ? "紧凑" : "舒适"}视图`);
  },
  toggleLayout: () =>
    set((s) => ({ layout: s.layout === "right" ? "bottom" : "right" })),
  setProxyUrl: async (proxyUrl) => set({ proxyUrl }),
  setAppPreferences: async (patch) =>
    set((s) => ({ appPrefs: { ...s.appPrefs, ...patch } })),
  loadMore: async () => {},
  setAiProvider: (aiProvider) => set({ aiProvider }),

  setModal: (modal, open) => {
    if (modal === "addAccount") set({ addAccountOpen: open, accountForm: null });
    if (modal === "cmdPalette") set({ cmdPaletteOpen: open });
    if (modal === "settings") set({ settingsOpen: open });
    if (modal === "shortcuts") set({ shortcutsOpen: open });
  },

  openPreview: (previewData) => set({ previewData }),

  showToast: (msg) => {
    window.clearTimeout(toastTimer);
    set({ toast: msg });
    toastTimer = window.setTimeout(() => set({ toast: null }), 2300);
  },
  ...(desktop ? desktopActions(set, get) : {}),
}));

const timeOnly = new Intl.DateTimeFormat("zh-CN", { hour: "2-digit", minute: "2-digit" });
const dateAndTime = new Intl.DateTimeFormat("zh-CN", {
  year: "numeric", month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit",
});

function mailTime(timestamp: number): string {
  if (!timestamp || Math.abs(timestamp) > 8_640_000_000_000) return "";
  const date = new Date(timestamp * 1000);
  return (date.toDateString() === new Date().toDateString() ? timeOnly : dateAndTime).format(date);
}

function attachmentLabel(meta: AttachmentMeta): string {
  return `附件 ${meta.index + 1} · ${meta.mimeType}`;
}

function displayMail(row: MessageSummary, body?: MessageThread, previous?: ReaderThread): ReaderThread {
  const selected = body?.selected;
  const messages = [...(body?.related ?? [])].reverse();
  if (selected) messages.push(selected);
  const text = messages.length ? messages.map((message, index) => ({
    sender: message.summary.sender,
    email: message.summary.senderEmail,
    time: mailTime(message.summary.date),
    body: message.text || message.summary.snippet || (message.summary.bodyCached ? "" : "正文尚未缓存"),
    html: message.html,
    collapsed: previous?.messages.length === messages.length
      ? previous.messages[index]?.collapsed : index < messages.length - 1,
  })) : [{ sender: row.sender, email: row.senderEmail, time: mailTime(row.date), body: row.snippet }];
  const attachments = selected?.attachments.map((meta) => ({
    index: meta.index,
    name: meta.name,
    size: meta.size < 1024 ? `${meta.size} B` : meta.size < 1024 ** 2
      ? `${(meta.size / 1024).toFixed(1)} KB` : `${(meta.size / 1024 ** 2).toFixed(1)} MB`,
    preview: attachmentLabel(meta),
  })) ?? (row.hasAttachments ? [{ name: "附件待加载", size: "", preview: "请等待正文加载" }] : []);
  return {
    id: row.id, accountId: row.accountId, folder: row.folder as FolderId,
    sender: row.sender || row.senderEmail, senderEmail: row.senderEmail,
    subject: row.subject, snippet: row.snippet, time: mailTime(row.date), unread: row.unread, starred: row.starred,
    otp: row.otp, snoozedUntil: row.snoozedUntil && row.snoozedUntil * 1000 > Date.now()
      ? dateAndTime.format(new Date(row.snoozedUntil * 1000)) : null,
    aiSummary: row.snippet, messages: text, attachments,
  };
}

function desktopActions(set: (state: Partial<MailState>) => void, get: () => MailState): Partial<MailState> {
  const cache = new Map<number, MessageThread>();
  const loadingBodies = new Map<number, Promise<MessageThread>>();
  const activeSync = new Set<string>();
  const nativeMobile = isMobilePlatform();
  const unlisten: (() => void)[] = [];
  let disposed = false;
  let manualSync = false;
  let mobileRun: { activeId: string | null; cancelled: boolean } | null = null;
  let listVersion = 0;
  let readyVersion = -1;
  let listTimer: number | undefined;
  let countsVersion = 0;
  let countsTimer: number | undefined;
  let composeVersion = 0;
  let composeBusy = false;
  let imageRequest: { id: number } | null = null;
  let proxyWrite = Promise.resolve();
  let proxyEdited = false;
  let committedProxy: string | undefined;
  let snoozeTimer: number | undefined;

  const errorToast = (error: unknown) => get().showToast(ipcError(error));
  let committedPreferences: AppPreferences = { closeToTray: false, notificationsEnabled: true };
  let preferencesVersion = 0;
  let preferencesWrite: Promise<void> = Promise.resolve().then(getAppPreferences).then((prefs) => {
    committedPreferences = prefs;
    if (!disposed && preferencesVersion === 0) set({ appPrefs: prefs });
  }).catch(errorToast);

  function applyAccount(account: ConnectedAccount) {
    const accounts = get().accounts;
    set({ accounts: accounts.some((item) => item.id === account.id)
      ? accounts.map((item) => item.id === account.id ? account : item) : [...accounts, account] });
  }

  function scheduleList(delay: number, reset = false) {
    const version = ++listVersion;
    window.clearTimeout(listTimer);
    if (reset) {
      loadedOffset = 0;
      set({ emails: [], totalCount: 0, hasMore: false, loadingMore: false });
    } else if (get().loadingMore) {
      set({ loadingMore: false });
    }
    listTimer = window.setTimeout(() => {
      void refresh(version).catch((error) => {
        if (!disposed && version === listVersion) errorToast(error);
      });
    }, delay);
  }

  function scheduleRefresh(delay = 120) {
    scheduleList(delay);
    const version = ++countsVersion;
    window.clearTimeout(countsTimer);
    countsTimer = window.setTimeout(() => {
      void getSidebarCounts().then((counts) => {
        if (disposed || version !== countsVersion) return;
        set({ sidebarCounts: counts });
        window.clearTimeout(snoozeTimer);
        if (counts.nextSnoozeAt != null) {
          const timeout = Math.max(0, counts.nextSnoozeAt * 1000 - Date.now() + 100);
          snoozeTimer = window.setTimeout(() => scheduleRefresh(0), Math.min(2_147_000_000, timeout));
        }
      }).catch((error) => {
        if (!disposed && version === countsVersion) errorToast(error);
      });
    }, Math.min(delay, 40));
  }

  const PAGE_SIZE = 100;
  let loadedOffset = 0;

  async function refresh(version: number) {
    const state = get();
    const query = state.searchQuery.trim();
    const accountId = state.accountId === "all" ? null : state.accountId;
    const { folder } = state;
    const limit = Math.max(PAGE_SIZE, Math.min(loadedOffset, 1000));
    const paged = await (query
      ? searchEmailsPaged({ query, accountId, folder, limit, offset: 0 })
      : listMessagesPaged({ accountId, folder, limit, offset: 0 }));
    const rows = paged.items;
    const current = get();
    if (disposed || version !== listVersion || current.accountId !== state.accountId ||
        current.folder !== folder || current.searchQuery !== state.searchQuery) return;
    loadedOffset = rows.length;
    readyVersion = version;
    const previous = new Map(current.emails.map((mail) => [mail.id, mail]));
    const emails = rows.map((row) => displayMail(row, cache.get(row.id), previous.get(row.id)));
    const nextPatch: Partial<MailState> = {
      emails,
      totalCount: paged.total,
      hasMore: paged.hasMore,
      loadingMore: false,
    };
    if (current.selectedId !== null && !rows.some((row) => row.id === current.selectedId)) {
      nextPatch.selectedId = null;
    }
    set(nextPatch);
  }

  async function loadMoreMessages() {
    const state = get();
    if (!state.hasMore || state.loadingMore || readyVersion !== listVersion) return;
    const version = listVersion;
    const query = state.searchQuery.trim();
    const accountId = state.accountId === "all" ? null : state.accountId;
    const { folder } = state;
    set({ loadingMore: true });
    try {
      const paged = query
        ? await searchEmailsPaged({ query, accountId, folder, limit: PAGE_SIZE, offset: loadedOffset })
        : await listMessagesPaged({ accountId, folder, limit: PAGE_SIZE, offset: loadedOffset });
      const current = get();
      if (disposed || version !== listVersion) return;
      loadedOffset += paged.items.length;
      const existingIds = new Set(current.emails.map((m) => m.id));
      const appended = paged.items
        .filter((row) => !existingIds.has(row.id))
        .map((row) => displayMail(row, cache.get(row.id)));
      set({
        emails: [...current.emails, ...appended],
        totalCount: paged.total,
        hasMore: paged.hasMore,
        loadingMore: false,
      });
    } catch (error) {
      if (!disposed && version === listVersion) {
        set({ loadingMore: false });
        errorToast(error);
      }
    }
  }

  function replaceBody(id: number, value: MessageThread) {
    if (cache.size >= 60 && !cache.has(id)) cache.delete(cache.keys().next().value!);
    cache.set(id, value);
    set({ emails: get().emails.map((mail) => {
      if (mail.id !== id) return mail;
      const rendered = displayMail(value.selected.summary, value, mail);
      return {
        ...rendered,
        folder: mail.folder,
        unread: mail.unread,
        starred: mail.starred,
        snoozedUntil: mail.snoozedUntil,
      };
    }) });
  }

  function loadBody(id: number): Promise<MessageThread> {
    const pending = loadingBodies.get(id);
    if (pending) return pending;
    const request = tauriInvoke<MessageThread>("fetch_message_body", { messageId: id }).then((value) => {
      if (!disposed) replaceBody(id, value);
      return value;
    }).finally(() => loadingBodies.delete(id));
    loadingBodies.set(id, request);
    return request;
  }

  function patchEmail(id: number, patch: Partial<MailThread>) {
    set({ emails: get().emails.map((mail) => mail.id === id ? { ...mail, ...patch } : mail) });
  }

  async function markRead(id: number, read: boolean) {
    await tauriInvoke("mark_read", { messageId: id, read });
    patchEmail(id, { unread: !read });
    scheduleRefresh(0);
  }

  async function move(id: number, target: FolderId) {
    await tauriInvoke("move_message", { messageId: id, target });
    cache.delete(id);
    if (get().selectedId === id) set({ selectedId: null });
  }

  async function submitCompose(payload: ComposePayload, send: boolean) {
    if (composeBusy) return;
    const account = get().accounts.find((account) => account.id === payload.fromId);
    if (!account) throw new Error("请先添加并选择发件账号");
    const init = get().composeInit;
    const req: OutgoingMail = {
      accountId: payload.fromId, to: payload.to, subject: payload.subject, body: payload.body,
      htmlBody: payload.htmlBody ?? undefined,
      cc: payload.cc, bcc: payload.bcc, attachments: payload.files,
      inlineAttachments: payload.inlineAttachments,
      draftId: payload.editingDraftId, replyToId: init?.replyToId,
      inReplyTo: init?.inReplyTo, references: init?.references,
    };
    const version = composeVersion;
    composeBusy = true;
    try {
      if (send && account.useProxy) await proxyWrite;
      const id = await tauriInvoke<number>(send ? "send_mail" : "save_draft", { req });
      cache.delete(id);
      if (get().selectedId === id) set({ selectedId: null });
      if (version === composeVersion) get().closeCompose();
      get().showToast(send ? "邮件已通过 SMTP 发送" : "已保存至「草稿箱」");
      scheduleRefresh(0);
    } finally {
      composeBusy = false;
    }
  }

  // Start after Zustand has installed the returned state and methods.
  queueMicrotask(() => {
    void tauriInvoke<ConnectedAccount[]>("list_accounts").then((accounts) => {
      if (!disposed) set({ accounts });
    }).catch(errorToast);
    void tauriInvoke<string>("get_proxy_url").then((proxyUrl) => {
      if (!disposed && !proxyEdited) {
        committedProxy = proxyUrl;
        set({ proxyUrl });
      }
    }).catch(errorToast);
    void listenMailEvents((status) => {
      if (status.phase === "syncing" || status.phase === "retrying") {
        activeSync.add(status.accountId);
        if (mobileRun?.cancelled && mobileRun.activeId === status.accountId) {
          void cancelMobileSync(status.accountId).catch(errorToast);
        }
      } else {
        activeSync.delete(status.accountId);
        const accounts = get().accounts;
        const account = accounts.find((item) => item.id === status.accountId);
        const nextStatus = status.phase === "auth_error" ? "auth_error" : status.phase === "done" ? "ok" : account?.status;
        if (account && nextStatus && account.status !== nextStatus) {
          set({ accounts: accounts.map((item) => item.id === account.id ? { ...item, status: nextStatus } : item) });
        }
      }
      set({ syncing: manualSync || activeSync.size > 0 });
    }, ({ accountId, messageIds }) => {
      const account = get().accounts.find((item) => item.id === accountId);
      get().showToast(`${account?.name ?? "邮箱"}收到 ${messageIds.length} 封新邮件`);
    }, () => scheduleRefresh()).then((dispose) => {
      if (disposed) dispose();
      else {
        unlisten.push(dispose);
        scheduleRefresh(0);
      }
    }).catch(errorToast);
    if (nativeMobile) {
      void listenMobileDeepLink((callbackUrl) => {
        // The account operation reports the final validation result.
        void completeMobileOAuth(callbackUrl).catch(() => {});
      }).then((dispose) => {
        if (disposed) dispose();
        else unlisten.push(dispose);
      }).catch(() => {});
    }
    scheduleRefresh(0);
  });
  import.meta.hot?.dispose(() => {
    disposed = true;
    unlisten.forEach((dispose) => dispose());
    window.clearTimeout(listTimer);
    window.clearTimeout(countsTimer);
    window.clearTimeout(snoozeTimer);
  });

  async function markMany(ids: number[], allUnread = false) {
    if (!allUnread && !ids.length) return;
    const failures = await tauriInvoke<{ messageId: number; error: string }[]>("mark_messages_read", {
      messageIds: ids, read: true, allUnread,
    });
    scheduleRefresh(0);
    if (allUnread) {
      get().showToast(failures.length ? `${failures.length} 封未能标为已读 · ${failures[0].error}`
        : "已将缓存中的全部未读邮件标为已读");
      return;
    }
    const failed = new Set(failures.map(({ messageId }) => messageId));
    const succeeded = new Set(ids.filter((id) => !failed.has(id)));
    set({ emails: get().emails.map((mail) => succeeded.has(mail.id) ? { ...mail, unread: false } : mail) });
    get().showToast(failures.length ? `${succeeded.size} 封已标为已读，${failures.length} 封失败 · ${failures[0].error}`
      : `已将 ${succeeded.size} 封邮件标为已读`);
  }

  return {
    setFolder: (folder) => {
      imageRequest = null;
      set({ folder, checkedIds: [], selectedId: null, remoteImagesLoaded: [], remoteImageHtml: null });
      scheduleList(0, true);
    },
    setAccountId: (id) => {
      imageRequest = null;
      set({ accountId: get().accountId === id ? "all" : id, checkedIds: [], selectedId: null,
        remoteImagesLoaded: [], remoteImageHtml: null });
      scheduleList(0, true);
    },
    setSearchQuery: (searchQuery) => {
      if (searchQuery === get().searchQuery) return;
      imageRequest = null;
      set({ searchQuery, checkedIds: [], selectedId: null, remoteImagesLoaded: [], remoteImageHtml: null });
      scheduleList(searchQuery.trim() ? 160 : 0, true);
    },
    selectEmail: (id) => {
      if (get().selectedId !== id) {
        imageRequest = null;
        set({ selectedId: id, remoteImagesLoaded: [], remoteImageHtml: null });
      }
      void (async () => {
        await loadBody(id);
        if (get().selectedId === id && get().emails.find((mail) => mail.id === id)?.unread) {
          await markRead(id, true);
        }
      })().catch(errorToast);
    },
    batchAction: (action) => {
      const ids = get().checkedIds;
      if (!ids.length) return;
      set({ checkedIds: [] });
      if (action === "read") {
        void markMany(ids).catch(errorToast);
        return;
      }
      void Promise.allSettled(ids.map((id) => move(id, action))).then((results) => {
        const failed = results.filter((result) => result.status === "rejected");
        get().showToast(failed.length ? `已处理 ${ids.length - failed.length} 封，${failed.length} 封失败 · ${String(failed[0].reason)}`
          : `已批量处理 ${ids.length} 封邮件`);
        scheduleRefresh(0);
      });
    },
    moveEmail: (id, target) => {
      void move(id, target).then(() => {
        get().showToast(target === "archive" ? "已归档邮件" : target === "trash" ? "已删除邮件" : "已移动邮件");
        scheduleRefresh(0);
      }).catch(errorToast);
    },
    snoozeEmail: (id) => {
      const deadline = new Date();
      deadline.setDate(deadline.getDate() + 1);
      deadline.setHours(9, 0, 0, 0);
      void tauriInvoke("snooze_message", { messageId: id, until: Math.floor(deadline.getTime() / 1000) })
        .then(() => {
          if (get().selectedId === id) set({ selectedId: null });
          get().showToast(`已加入「稍后处理」，将在 ${dateAndTime.format(deadline)} 返回原文件夹`);
          scheduleRefresh(0);
        }).catch(errorToast);
    },
    toggleStar: (id) => {
      const row = get().emails.find((mail) => mail.id === id);
      if (!row) return;
      void tauriInvoke("toggle_star", { messageId: id, starred: !row.starred })
        .then(() => {
          patchEmail(id, { starred: !row.starred });
          scheduleRefresh(0);
        }).catch(errorToast);
    },
    toggleUnread: (id) => {
      const row = get().emails.find((mail) => mail.id === id);
      if (row) void markRead(id, row.unread).catch(errorToast);
    },
    toggleRemoteImages: (id) => {
      if (get().remoteImageHtml?.id === id) {
        set({ remoteImageHtml: null, remoteImagesLoaded: [] });
        return;
      }
      if (imageRequest?.id === id) return;
      const request = { id };
      imageRequest = request;
      void tauriInvoke<string | null>("preview_remote_images", { messageId: id }).then((html) => {
        if (get().selectedId !== id || imageRequest !== request) return;
        if (!html) { get().showToast("此邮件没有远程图片"); return; }
        set({ remoteImageHtml: { id, html }, remoteImagesLoaded: [id] });
      }).catch((error) => {
        if (imageRequest === request) errorToast(error);
      }).finally(() => {
        if (imageRequest === request) imageRequest = null;
      });
    },
    sendQuickReply: async (id, text) => {
      const row = get().emails.find((mail) => mail.id === id);
      if (!row || !text.trim()) return false;
      const recipient = cache.get(id)?.selected.summary.replyTo || row.senderEmail;
      const req: OutgoingMail = { accountId: row.accountId, to: recipient,
        subject: /^re:/i.test(row.subject) ? row.subject : `Re: ${row.subject}`, body: text.trim(), replyToId: id };
      try {
        if (get().accounts.find((account) => account.id === row.accountId)?.useProxy) await proxyWrite;
        await tauriInvoke<number>("send_mail", { req });
        get().showToast("邮件已通过 SMTP 发送");
        scheduleRefresh(0);
        if (get().selectedId === id) void loadBody(id).catch(errorToast);
        return true;
      } catch (error) {
        errorToast(error);
        return false;
      }
    },
    markAllRead: () => {
      void markMany([], true).catch(errorToast);
    },
    addAccount: async (input, setupId) => {
      try {
        const account = await addDesktopAccount(input, setupId);
        applyAccount(account);
        get().showToast(`已接入 ${account.name}（${account.email}）`);
        void tauriInvoke<SyncResult>("sync_account", { accountId: account.id }).then((result) => {
          if (result.error) get().showToast(result.error);
          scheduleRefresh(0);
        }).catch(errorToast);
        return true;
      } catch (error) {
        errorToast(error);
        return false;
      }
    },
    removeAccount: (id) => {
      void tauriInvoke("remove_account", { accountId: id }).then(() => {
        const state = get();
        const removed = new Set(state.emails.filter((mail) => mail.accountId === id).map((mail) => mail.id));
        for (const [messageId, value] of cache) if (value.selected.summary.accountId === id) cache.delete(messageId);
        activeSync.delete(id);
        set({ accounts: state.accounts.filter((a) => a.id !== id), emails: state.emails.filter((mail) => !removed.has(mail.id)),
          accountId: state.accountId === id ? "all" : state.accountId,
          selectedId: state.selectedId && removed.has(state.selectedId) ? null : state.selectedId,
          syncing: manualSync || activeSync.size > 0 });
        get().showToast("已移除邮箱账号");
        scheduleRefresh(0);
      }).catch(errorToast);
    },
    fixAccountAuth: (id) => {
      if (!get().accounts.some((account) => account.id === id)) return;
      set({ accountForm: { id, mode: "reauth" }, addAccountOpen: true, settingsOpen: false });
    },
    reauthAccount: async (id, password) => {
      if (get().accounts.find((account) => account.id === id)?.useProxy) await proxyWrite;
      const account = await tauriInvoke<ConnectedAccount>("reauth_account", { accountId: id, password });
      applyAccount(account);
      get().showToast(`${account.name} 重新授权成功，正在恢复同步`);
    },
    updateAccount: async (id, req) => {
      if (req.useProxy) await proxyWrite;
      const account = await tauriInvoke<ConnectedAccount>("update_account", { accountId: id, req });
      applyAccount(account);
    },
    setAccountProxy: async (id, enabled) => {
      if (enabled) await proxyWrite;
      const account = await tauriInvoke<ConnectedAccount>("set_account_proxy", { accountId: id, enabled });
      applyAccount(account);
    },
    triggerSync: () => {
      if (manualSync) return;
      const accounts = get().accounts;
      if (!accounts.length) { get().showToast("请先添加邮箱账号"); return; }
      manualSync = true;
      set({ syncing: true });
      if (nativeMobile) {
        const targets = get().accountId === "all"
          ? accounts.map((a) => a.id)
          : [get().accountId];
        const run = { activeId: null as string | null, cancelled: false };
        mobileRun = run;
        set({ mobileSyncRunning: true });
        void proxyWrite
          .then(async () => {
            let totalNew = 0;
            let hasMore = false;
            const failures: string[] = [];
            for (const id of targets) {
              if (run.cancelled) break;
              run.activeId = id;
              try {
                const res = await syncMobileIncremental(id);
                totalNew += res.newMessages;
                hasMore ||= res.hasMore;
                run.cancelled ||= res.cancelled;
                if (res.error) failures.push(res.error);
              } catch (error) {
                failures.push(ipcError(error));
              } finally {
                run.activeId = null;
              }
            }
            if (run.cancelled) get().showToast("已取消同步");
            else if (failures.length) get().showToast(`${failures.length} 个账号同步失败 · ${failures[0]}`);
            else if (hasMore) get().showToast("已同步一批邮件，稍后可继续同步");
            else get().showToast(totalNew ? `增量同步完成，收到 ${totalNew} 封新邮件` : "已是最新邮件");
            scheduleRefresh(0);
          })
          .catch(errorToast)
          .finally(() => {
            mobileRun = null;
            manualSync = false;
            set({ syncing: activeSync.size > 0, mobileSyncRunning: false });
          });
        return;
      }
      void proxyWrite.then(() => tauriInvoke<SyncResult[]>("sync_all_accounts")).then((results) => {
        const failed = results.filter((result) => result.error);
        if (failed.length) get().showToast(`${failed.length} 个账号同步失败 · ${failed[0].error}`);
        else get().showToast(`已同步 ${results.length} 个账号`);
        scheduleRefresh(0);
      }).catch(errorToast).finally(() => {
        manualSync = false;
        set({ syncing: activeSync.size > 0 });
      });
    },
    cancelSync: () => {
      if (!mobileRun || mobileRun.cancelled) return;
      mobileRun.cancelled = true;
      if (mobileRun.activeId) {
        void cancelMobileSync(mobileRun.activeId).catch(errorToast);
      }
    },
    openCompose: (init) => {
      const version = ++composeVersion;
      const draftId = init?.draftId;
      if (draftId != null) {
        void tauriInvoke<OutgoingMail>("get_draft", { draftId }).then((saved) => {
          if (disposed || version !== composeVersion) return;
          set({ composeOpen: true, composeInit: { ...init, draftId: saved.draftId ?? draftId, fromId: saved.accountId,
            to: saved.to, cc: saved.cc, bcc: saved.bcc, subject: saved.subject, body: saved.body,
            htmlBody: saved.htmlBody ?? saved.html ?? null,
            files: saved.attachments, inlineAttachments: saved.inlineAttachments ?? [],
            replyToId: saved.replyToId ?? undefined, inReplyTo: saved.inReplyTo,
            references: saved.references ?? [] } });
        }).catch((error) => {
          if (!disposed && version === composeVersion) errorToast(error);
        });
        return;
      }
      if (init?.replyToId && init.to) {
        const address = cache.get(init.replyToId)?.selected.summary.replyTo;
        if (address) init = { ...init, to: address };
      }
      set({ composeOpen: true, composeInit: init ?? null });
    },
    closeCompose: () => { ++composeVersion; set({ composeOpen: false, composeInit: null }); },
    saveDraft: (payload) => { void submitCompose(payload, false).catch(errorToast); },
    sendMail: (payload) => { void submitCompose(payload, true).catch(errorToast); },
    setProxyUrl: (url) => {
      proxyEdited = true;
      const proxyUrl = url.trim();
      const write = proxyWrite.then(async () => {
        if (committedProxy === proxyUrl) return;
        await tauriInvoke("set_proxy_url", { url: proxyUrl });
        committedProxy = proxyUrl;
        set({ proxyUrl });
      });
      proxyWrite = write.catch(() => {});
      return write;
    },
    setAppPreferences: (patch) => {
      const version = ++preferencesVersion;
      set({ appPrefs: { ...get().appPrefs, ...patch } });
      const write = preferencesWrite.then(async () => {
        try {
          committedPreferences = await saveAppPreferences(patch);
        } finally {
          if (!disposed && version === preferencesVersion) set({ appPrefs: committedPreferences });
        }
      });
      preferencesWrite = write.catch(() => {});
      return write;
    },
    loadMore: loadMoreMessages,
  };
}
