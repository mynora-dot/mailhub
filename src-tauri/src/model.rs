use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthType {
    Password,
    AuthCode,
    Oauth2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    Tls,
    StartTls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthProvider {
    Gmail,
    Outlook,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    pub domains: Vec<String>,
    pub group: String,
    pub color: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub imap_security: Security,
    pub imap_username: Option<String>,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: Security,
    pub auth_type: AuthType,
    pub oauth_provider: Option<OAuthProvider>,
    pub requires_imap_id: bool,
    pub auth_guide: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionConfig {
    pub email: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub imap_security: Option<Security>,
    pub imap_username: Option<String>,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: Option<Security>,
    pub smtp_username: Option<String>,
    pub auth_type: AuthType,
    pub oauth_provider: Option<OAuthProvider>,
    #[serde(default)]
    pub requires_imap_id: bool,
    #[serde(default)]
    pub use_proxy: bool,
}

impl ConnectionConfig {
    pub fn incoming_security(&self) -> Security {
        self.imap_security.unwrap_or(if self.imap_port == 143 {
            Security::StartTls
        } else {
            Security::Tls
        })
    }

    pub fn outgoing_security(&self) -> Security {
        self.smtp_security
            .unwrap_or(if matches!(self.smtp_port, 25 | 587) {
                Security::StartTls
            } else {
                Security::Tls
            })
    }

    pub fn incoming_user(&self) -> &str {
        self.imap_username.as_deref().unwrap_or(&self.email)
    }

    pub fn outgoing_user(&self) -> &str {
        self.smtp_username.as_deref().unwrap_or(&self.email)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestRequest {
    #[serde(flatten)]
    pub config: ConnectionConfig,
    pub password: Option<String>,
    #[serde(default)]
    pub prepare_add: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub message: String,
    pub rfc2971_id_sent: bool,
    pub setup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub email: String,
    pub color: String,
    pub group: String,
    pub protocol: String,
    pub status: String,
    pub use_proxy: bool,
    pub config: ConnectionConfig,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAccount {
    pub setup_id: String,
    pub name: String,
    pub color: String,
    pub group: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUpdate {
    pub name: Option<String>,
    pub color: Option<String>,
    pub group: Option<String>,
    pub use_proxy: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub account_id: String,
    pub path: String,
    pub name: String,
    pub role: String,
    pub uid_validity: Option<u32>,
    #[serde(skip)]
    pub last_synced_uid: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMeta {
    pub index: usize,
    pub name: String,
    pub mime_type: String,
    pub size: usize,
}

#[derive(Debug, Default, Clone)]
pub struct MessageHeader {
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub sender: String,
    pub sender_email: String,
    pub reply_to: Option<String>,
    pub subject: String,
    pub date: i64,
    pub has_attachments: bool,
    pub raw_headers: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: i64,
    pub account_id: String,
    pub folder: String,
    pub thread_key: String,
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub sender: String,
    pub sender_email: String,
    pub reply_to: Option<String>,
    pub subject: String,
    pub date: i64,
    pub snippet: String,
    pub unread: bool,
    pub starred: bool,
    pub otp: Option<String>,
    pub snoozed_until: Option<i64>,
    pub has_attachments: bool,
    pub body_cached: bool,
    pub has_remote_images: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageBody {
    pub summary: MessageSummary,
    pub text: String,
    pub html: Option<String>,
    pub attachments: Vec<AttachmentMeta>,
    pub raw_headers: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageThread {
    pub selected: MessageBody,
    pub related: Vec<MessageBody>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedAttachment {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingAttachment {
    pub name: String,
    pub mime_type: Option<String>,
    pub bytes_base64: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineAttachment {
    pub cid: String,
    #[serde(flatten)]
    pub file: OutgoingAttachment,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingMail {
    pub account_id: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub cc: String,
    #[serde(default)]
    pub bcc: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html_body: Option<String>,
    #[serde(default)]
    pub attachments: Vec<OutgoingAttachment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inline_attachments: Vec<InlineAttachment>,
    pub draft_id: Option<i64>,
    pub reply_to_id: Option<i64>,
    pub in_reply_to: Option<String>,
    #[serde(default)]
    pub references: Vec<String>,
}

impl OutgoingMail {
    pub(crate) fn rich_body(&self) -> Option<&str> {
        self.html_body.as_deref().or(self.html.as_deref())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppPreferences {
    pub close_to_tray: bool,
    pub notifications_enabled: bool,
}

impl Default for AppPreferences {
    fn default() -> Self {
        Self {
            close_to_tray: false,
            notifications_enabled: true,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppPreferencesUpdate {
    pub close_to_tray: Option<bool>,
    pub notifications_enabled: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedMessages {
    pub items: Vec<MessageSummary>,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct FolderCount {
    pub total: u64,
    pub unread: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidebarCounts {
    pub folders: std::collections::BTreeMap<String, FolderCount>,
    pub account_unread: std::collections::BTreeMap<String, u64>,
    pub unread_total: u64,
    pub next_snooze_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub account_id: String,
    pub phase: &'static str,
    pub folder: Option<String>,
    pub processed: usize,
    pub total: usize,
    pub new_messages: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewMailEvent {
    pub account_id: String,
    pub message_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub account_id: String,
    pub new_messages: usize,
    pub error: Option<String>,
}
