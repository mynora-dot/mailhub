CREATE TABLE mail_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    account_id TEXT REFERENCES accounts(id) ON DELETE CASCADE,
    sender_contains TEXT,
    subject_contains TEXT,
    mark_read INTEGER NOT NULL DEFAULT 0,
    star INTEGER NOT NULL DEFAULT 0,
    archive INTEGER NOT NULL DEFAULT 0,
    mute_notification INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX mail_rules_by_account ON mail_rules(account_id);

-- Persist the local rule overrides separately from the server flags.
ALTER TABLE messages ADD COLUMN rule_read INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN rule_star INTEGER NOT NULL DEFAULT 0;

-- Keep the remote role on the message so date-ordered mailbox pages can use
-- role indexes. Snooze is time-dependent and is tested at query time.
ALTER TABLE messages ADD COLUMN remote_role TEXT NOT NULL DEFAULT 'custom';
UPDATE messages SET remote_role=coalesce(
    (SELECT role FROM folders WHERE id=messages.folder_id), 'custom'
) WHERE folder_id IS NOT NULL;
ALTER TABLE messages ADD COLUMN base_role TEXT AS (
    CASE WHEN local_archive THEN 'archive' ELSE coalesce(local_role, remote_role) END
) VIRTUAL;

CREATE TRIGGER messages_role_after_insert AFTER INSERT ON messages
WHEN new.folder_id IS NOT NULL BEGIN
    UPDATE messages SET remote_role=(SELECT role FROM folders WHERE id=new.folder_id)
    WHERE id=new.id;
END;
CREATE TRIGGER messages_role_after_move AFTER UPDATE OF folder_id ON messages
WHEN old.folder_id IS NOT new.folder_id BEGIN
    UPDATE messages SET remote_role=coalesce((SELECT role FROM folders WHERE id=new.folder_id), 'custom')
    WHERE id=new.id;
END;
CREATE TRIGGER messages_role_after_folder_change AFTER UPDATE OF role ON folders
WHEN old.role <> new.role BEGIN
    UPDATE messages SET remote_role=new.role WHERE folder_id=new.id;
END;

CREATE INDEX messages_by_account_date ON messages(account_id, sent_at DESC, id DESC);
CREATE INDEX messages_by_role_date ON messages(base_role, sent_at DESC, id DESC, snoozed_until);
CREATE INDEX messages_by_account_role_date
    ON messages(account_id, base_role, sent_at DESC, id DESC, snoozed_until);
CREATE INDEX messages_starred_by_date ON messages(sent_at DESC, id DESC, account_id)
    WHERE starred=1 AND coalesce(local_role, remote_role)<>'trash';
CREATE INDEX messages_starred_by_account_date ON messages(account_id, sent_at DESC, id DESC)
    WHERE starred=1 AND coalesce(local_role, remote_role)<>'trash';
CREATE INDEX messages_by_snooze ON messages(snoozed_until) WHERE snoozed_until IS NOT NULL;
-- The exact sidebar totals scan this index without touching message bodies.
CREATE INDEX messages_sidebar
    ON messages(account_id, remote_role, local_role, local_archive, snoozed_until, unread, starred);
PRAGMA user_version = 4;
