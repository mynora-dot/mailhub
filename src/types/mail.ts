export type AccountGroup = "国内常用" | "工作企业邮" | "海外邮箱";

export type AccountStatus = "ok" | "syncing" | "auth_error";

export type FolderId =
  | "inbox"
  | "starred"
  | "snoozed"
  | "sent"
  | "drafts"
  | "archive"
  | "trash";

export type MailFilter = "all" | "unread" | "otp" | "attachment";

export interface MailAccount {
  id: string;
  name: string;
  email: string;
  color: string;
  group: AccountGroup;
  protocol: string;
  status: AccountStatus;
  useProxy?: boolean;
}

export interface MailAttachment {
  name: string;
  size: string;
  preview: string;
}

export interface ThreadMessage {
  sender: string;
  email: string;
  time: string;
  body: string;
  collapsed?: boolean;
}

export interface MailThread {
  id: number;
  accountId: string;
  folder: FolderId;
  sender: string;
  senderEmail: string;
  subject: string;
  snippet: string;
  time: string;
  unread: boolean;
  starred: boolean;
  otp: string | null;
  snoozedUntil: string | null;
  aiSummary: string;
  attachments: MailAttachment[];
  messages: ThreadMessage[];
}

export interface ProviderPreset {
  id: string;
  name: string;
  domains: string[];
  group: AccountGroup;
  color: string;
  imapHost: string;
  imapPort: number;
  smtpHost: string;
  smtpPort: number;
  authType: "auth_code" | "password" | "oauth2";
  requiresImapId: boolean;
  authGuide: string;
  defaultEmail: string;
}

export interface ComposeDraftInit {
  draftId?: number | null;
  title?: string;
  fromId?: string;
  to?: string;
  subject?: string;
  body?: string;
}

export interface PreviewModalData {
  title: string;
  kind: "attachment" | "raw";
  content: string;
  fileName?: string;
  fileSize?: string;
}
