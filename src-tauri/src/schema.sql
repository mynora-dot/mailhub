-- Base schema for fresh databases. Database::initialize applies later migrations.
CREATE TABLE accounts (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL UNIQUE COLLATE NOCASE,
    account_json TEXT NOT NULL
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE folders (
    id INTEGER PRIMARY KEY,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    role TEXT NOT NULL,
    uid_validity INTEGER,
    last_synced_uid INTEGER,
    UNIQUE (account_id, path)
);
CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    folder_id INTEGER REFERENCES folders(id) ON DELETE CASCADE,
    uid INTEGER,
    local_role TEXT,
    message_id TEXT,
    in_reply_to TEXT,
    refs TEXT NOT NULL DEFAULT '[]',
    thread_key TEXT NOT NULL,
    sender TEXT NOT NULL,
    sender_email TEXT NOT NULL,
    reply_to TEXT,
    subject TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    wire_size INTEGER NOT NULL DEFAULT 0,
    unread INTEGER NOT NULL DEFAULT 0,
    starred INTEGER NOT NULL DEFAULT 0,
    snoozed_until INTEGER,
    local_archive INTEGER NOT NULL DEFAULT 0,
    raw_headers TEXT NOT NULL DEFAULT '',
    snippet TEXT NOT NULL DEFAULT '',
    text_body TEXT NOT NULL DEFAULT '',
    html_body TEXT,
    html_with_images TEXT,
    otp TEXT,
    body_cached INTEGER NOT NULL DEFAULT 0,
    has_attachments INTEGER NOT NULL DEFAULT 0,
    attachment_names TEXT NOT NULL DEFAULT '',
    draft_json TEXT,
    UNIQUE (folder_id, uid)
);
CREATE INDEX messages_by_date ON messages(sent_at DESC, id DESC);
CREATE INDEX messages_by_header_id ON messages(account_id, message_id);
CREATE INDEX messages_by_thread ON messages(account_id, thread_key, sent_at);
CREATE INDEX unread_messages ON messages(unread) WHERE unread = 1;
CREATE TABLE attachments (
    message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    part_index INTEGER NOT NULL,
    name TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    size INTEGER NOT NULL,
    bytes BLOB,
    content_id TEXT,
    PRIMARY KEY (message_id, part_index)
);
-- Trigrams support substrings in Chinese text and Latin email addresses.
CREATE VIRTUAL TABLE message_fts USING fts5(
    sender, sender_email, subject, text_body, snippet, otp, attachment_names,
    content='messages', content_rowid='id', tokenize='trigram'
);
CREATE TRIGGER fts_after_insert AFTER INSERT ON messages BEGIN
    INSERT INTO message_fts(rowid, sender, sender_email, subject, text_body, snippet, otp, attachment_names)
    VALUES (new.id, new.sender, new.sender_email, new.subject, new.text_body, new.snippet, new.otp, new.attachment_names);
END;
CREATE TRIGGER fts_after_delete AFTER DELETE ON messages BEGIN
    INSERT INTO message_fts(message_fts, rowid, sender, sender_email, subject, text_body, snippet, otp, attachment_names)
    VALUES ('delete', old.id, old.sender, old.sender_email, old.subject, old.text_body, old.snippet, old.otp, old.attachment_names);
END;
CREATE TRIGGER fts_after_update
AFTER UPDATE OF sender, sender_email, subject, text_body, snippet, otp, attachment_names ON messages BEGIN
    INSERT INTO message_fts(message_fts, rowid, sender, sender_email, subject, text_body, snippet, otp, attachment_names)
    VALUES ('delete', old.id, old.sender, old.sender_email, old.subject, old.text_body, old.snippet, old.otp, old.attachment_names);
    INSERT INTO message_fts(rowid, sender, sender_email, subject, text_body, snippet, otp, attachment_names)
    VALUES (new.id, new.sender, new.sender_email, new.subject, new.text_body, new.snippet, new.otp, new.attachment_names);
END;
PRAGMA user_version = 3;
