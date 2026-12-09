import { detectLocalProvider } from "@/data/providers";
import type { MailAccount, ProviderPreset } from "@/types/mail";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export type DetectedPreset = ProviderPreset & {
  imapSecurity?: "tls" | "starttls";
  imapUsername?: string | null;
  smtpSecurity?: "tls" | "starttls";
  oauthProvider?: "gmail" | "outlook" | null;
};

const detectedProviders = new Map<string, { until: number; request: Promise<DetectedPreset> }>();

function emailKey(email: string) {
  return email.trim().toLowerCase();
}

function detectOnDesktop(email: string): Promise<DetectedPreset> {
  const key = emailKey(email);
  const cached = detectedProviders.get(key);
  if (cached && cached.until > Date.now()) return cached.request;
  if (detectedProviders.size >= 32) detectedProviders.clear();
  const request = tauriInvoke<Omit<DetectedPreset, "defaultEmail">>("detect_provider", { email })
    .then((preset) => ({ ...preset, defaultEmail: email }))
    .catch((error: unknown) => {
      if (detectedProviders.get(key)?.request === request) detectedProviders.delete(key);
      throw error;
    });
  detectedProviders.set(key, { until: Date.now() + 60_000, request });
  return request;
}

export async function detectProviderIpc(email: string): Promise<DetectedPreset> {
  if (isTauriRuntime()) {
    try { return await detectOnDesktop(email); } catch { /* The static hint can still render. */ }
  }
  return detectLocalProvider(email);
}

export interface ConnectionTestResponse {
  ok: boolean;
  message: string;
  rfc2971IdSent: boolean;
  setupId?: string | null;
}

interface ConnectionTestPayload {
  email: string;
  imapHost: string;
  imapPort: number;
  smtpHost: string;
  smtpPort: number;
  authType: ProviderPreset["authType"];
  requiresImapId: boolean;
  useProxy: boolean;
  password?: string;
  imapSecurity?: DetectedPreset["imapSecurity"];
  imapUsername?: DetectedPreset["imapUsername"];
  smtpSecurity?: DetectedPreset["smtpSecurity"];
  oauthProvider?: DetectedPreset["oauthProvider"];
}

export async function testAccountConnectionIpc(payload: ConnectionTestPayload): Promise<ConnectionTestResponse> {
  if (isTauriRuntime()) {
    return tauriInvoke<ConnectionTestResponse>("test_account_connection", {
      req: { ...payload, prepareAdd: true },
    });
  }
  return {
    ok: true,
    message: `已连接 ${payload.email} (${payload.imapHost}:${payload.imapPort})`,
    rfc2971IdSent: payload.requiresImapId,
  };
}

export type ConnectedAccount = MailAccount & {
  config?: ConnectionTestPayload;
};

export type AccountChanges = Partial<Pick<MailAccount, "name" | "color" | "group" | "useProxy">>;

export async function addDesktopAccount(account: MailAccount, setupId?: string | null): Promise<ConnectedAccount> {
  if (!setupId) throw new Error("请重新测试邮箱连接后保存账号");
  return tauriInvoke<ConnectedAccount>("add_account", {
    req: { setupId, name: account.name, color: account.color, group: account.group },
  });
}

export interface MessageSummary {
  id: number;
  accountId: string;
  folder: string;
  threadKey: string;
  messageId: string | null;
  inReplyTo: string | null;
  references: string[];
  replyTo: string | null;
  sender: string;
  senderEmail: string;
  subject: string;
  date: number;
  snippet: string;
  unread: boolean;
  starred: boolean;
  otp: string | null;
  snoozedUntil: number | null;
  hasAttachments: boolean;
  bodyCached: boolean;
  hasRemoteImages: boolean;
}

export interface AttachmentMeta {
  index: number;
  name: string;
  mimeType: string;
  size: number;
}

export interface MessageBody {
  summary: MessageSummary;
  text: string;
  html: string | null;
  attachments: AttachmentMeta[];
  rawHeaders: string;
}

export interface MessageThread {
  selected: MessageBody;
  related: MessageBody[];
}

export interface OutgoingAttachment {
  name: string;
  mimeType: string | null;
  bytesBase64: string;
}

export interface InlineAttachment extends OutgoingAttachment {
  cid: string;
}

export interface OutgoingMail {
  accountId: string;
  to: string;
  cc?: string;
  bcc?: string;
  subject: string;
  body: string;
  html?: string | null;
  htmlBody?: string | null;
  attachments?: OutgoingAttachment[];
  inlineAttachments?: InlineAttachment[];
  draftId?: number | null;
  replyToId?: number | null;
  inReplyTo?: string | null;
  references?: string[];
}

export interface AppPreferences {
  closeToTray: boolean;
  notificationsEnabled: boolean;
}

export interface PagedMessages {
  items: MessageSummary[];
  total: number;
  hasMore: boolean;
}

export interface FolderCount {
  total: number;
  unread: number;
}

export interface SidebarCounts {
  folders: Record<string, FolderCount>;
  accountUnread: Record<string, number>;
  unreadTotal: number;
  nextSnoozeAt?: number | null;
}

export const getAppPreferences = () => tauriInvoke<AppPreferences>("get_app_preferences");
export const saveAppPreferences = (req: Partial<AppPreferences>) =>
  tauriInvoke<AppPreferences>("save_app_preferences", { req });
export const getSidebarCounts = () => tauriInvoke<SidebarCounts>("get_sidebar_counts");
export const listMessagesPaged = (args: {
  accountId?: string | null;
  folder?: string | null;
  limit?: number;
  offset?: number;
}) => tauriInvoke<PagedMessages>("list_messages_paged", args);
export const searchEmailsPaged = (args: {
  query: string;
  accountId?: string | null;
  folder?: string | null;
  limit?: number;
  offset?: number;
}) => tauriInvoke<PagedMessages>("search_emails_paged", args);

export interface RuleActions {
  markRead: boolean;
  star: boolean;
  archive: boolean;
  muteNotification: boolean;
}

export interface MailRule {
  id: number;
  name: string;
  enabled: boolean;
  accountId: string | null;
  senderContains: string | null;
  subjectContains: string | null;
  actions: RuleActions;
}

export type RuleInput = Pick<MailRule, "name"> & Partial<Omit<MailRule, "name" | "actions">> & {
  actions: Partial<RuleActions>;
};

export const listRules = () => tauriInvoke<MailRule[]>("list_rules");
export const saveRule = (req: RuleInput) => tauriInvoke<MailRule>("save_rule", { req });
export const deleteRule = (ruleId: number) => tauriInvoke<void>("delete_rule", { ruleId });
export const applyRulesNow = (accountId?: string) =>
  tauriInvoke<{ matched: number; changed: number }>("apply_rules_now", { accountId });

export interface SyncStatus {
  accountId: string;
  phase: "syncing" | "retrying" | "done" | "auth_error" | "error" | "cancelled";
  folder: string | null;
  processed: number;
  total: number;
  newMessages: number;
  error: string | null;
}

export interface SyncResult {
  accountId: string;
  newMessages: number;
  error: string | null;
}

export interface NewMailEvent {
  accountId: string;
  messageIds: number[];
}

export async function listenMailEvents(
  onStatus: (payload: SyncStatus) => void,
  onNewMail: (payload: NewMailEvent) => void,
  onMessagesChanged: () => void,
): Promise<() => void> {
  const { listen } = await import("@tauri-apps/api/event");
  const subscriptions = await Promise.allSettled([
    listen<SyncStatus>("mailhub://sync-status", ({ payload }) => onStatus(payload)),
    listen<NewMailEvent>("mailhub://new-mail", ({ payload }) => onNewMail(payload)),
    listen("mailhub://messages-changed", onMessagesChanged),
  ]);
  const unlisten = () => {
    for (const result of subscriptions) if (result.status === "fulfilled") result.value();
  };
  for (const result of subscriptions) {
    if (result.status === "rejected") {
      unlisten();
      throw result.reason;
    }
  }
  return unlisten;
}

function toAttachment(file: File): Promise<OutgoingAttachment> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error(`无法读取附件 ${file.name}`));
    reader.onload = () => resolve({ name: file.name, mimeType: file.type || null,
      bytesBase64: String(reader.result).split(",", 2)[1] ?? "" });
    reader.readAsDataURL(file);
  });
}

export function attachmentBytes(file: OutgoingAttachment): number {
  return file.bytesBase64.length * 3 / 4 - (file.bytesBase64.match(/=+$/)?.[0].length ?? 0);
}

export async function readAttachments(files: File[], existing: OutgoingAttachment[]): Promise<OutgoingAttachment[]> {
  const bytes = existing.reduce((size, file) => size + attachmentBytes(file), 0)
    + files.reduce((size, file) => size + file.size, 0);
  if (files.length + existing.length > 40 || bytes > 24 * 1024 * 1024) {
    throw new Error("最多选择 40 个附件，合计不能超过 24 MiB");
  }
  return Promise.all(files.map(toAttachment));
}

export const AI_PRESETS = {
  deepseek: { label: "DeepSeek (V4 Flash)", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-v4-flash" },
  openai: { label: "OpenAI (GPT-4o-mini)", baseUrl: "https://api.openai.com/v1", model: "gpt-4o-mini" },
  anthropic: { label: "Anthropic (Claude Sonnet)", baseUrl: "https://api.anthropic.com/v1", model: "claude-sonnet-4-6" },
  ollama: { label: "本地 Ollama (Qwen2.5)", baseUrl: "http://127.0.0.1:11434/v1", model: "qwen2.5" },
};

export type AiProvider = keyof typeof AI_PRESETS;

export interface AiConfig {
  provider: AiProvider;
  baseUrl: string;
  model: string;
  useProxy: boolean;
}

export type AiConfigView = AiConfig & { hasApiKey: boolean };

export const getAiConfig = () => tauriInvoke<AiConfigView>("get_ai_config");
export const saveAiConfig = (config: AiConfig, apiKey: string, clearApiKey: boolean) =>
  tauriInvoke<AiConfigView>("save_ai_config", { req: { config, apiKey: apiKey || undefined, clearApiKey } });

export const runMailAi = (task: "summarize" | "translate" | "draft_reply", messageId: number) =>
  tauriInvoke<string>(`ai_${task}`, { messageId });

export const polishDraft = (body: string) => tauriInvoke<string>("ai_polish", { body });

export interface MobileSyncResult {
  accountId: string;
  newMessages: number;
  processed: number;
  hasMore: boolean;
  cancelled: boolean;
  error: string | null;
}

export const completeMobileOAuth = (callbackUrl: string) =>
  tauriInvoke<void>("complete_mobile_oauth", { callbackUrl });

export const syncMobileIncremental = (accountId: string) =>
  tauriInvoke<MobileSyncResult>("sync_mobile_incremental", { accountId });

export const cancelMobileSync = (accountId: string) =>
  tauriInvoke<boolean>("cancel_mobile_sync", { accountId });

export async function listenMobileDeepLink(
  onUrl: (url: string) => void,
): Promise<() => void> {
  const { listen } = await import("@tauri-apps/api/event");
  return listen<string | string[]>("deep-link://new-url", ({ payload }) => {
    const urls = Array.isArray(payload) ? payload : [payload];
    for (const url of urls) {
      if (typeof url === "string" &&
          /^(mailhub:\/\/oauth\/callback|com\.googleusercontent\.apps\.[a-z0-9-]+:\/oauth2redirect)\?/i.test(url)) {
        onUrl(url);
      }
    }
  });
}

export function ipcError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
