//! Device-local rules for received mail. Every matching rule contributes actions.

use crate::{
    db::Database,
    error::{Error, Result},
};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RuleActions {
    pub mark_read: bool,
    pub star: bool,
    pub archive: bool,
    pub mute_notification: bool,
}

impl RuleActions {
    fn merge(&mut self, other: Self) {
        self.mark_read |= other.mark_read;
        self.star |= other.star;
        self.archive |= other.archive;
        self.mute_notification |= other.mute_notification;
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSpec {
    pub name: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub account_id: Option<String>,
    pub sender_contains: Option<String>,
    pub subject_contains: Option<String>,
    pub actions: RuleActions,
}

fn enabled() -> bool {
    true
}

#[derive(Debug, Serialize)]
pub struct MailRule {
    pub id: i64,
    #[serde(flatten)]
    pub spec: RuleSpec,
}

#[derive(Deserialize)]
pub struct SaveRule {
    pub id: Option<i64>,
    #[serde(flatten)]
    spec: RuleSpec,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct ApplyResult {
    pub matched: usize,
    pub changed: usize,
}

const RULES: &str = "SELECT id,name,enabled,account_id,sender_contains,subject_contains,
                     mark_read,star,archive,mute_notification FROM mail_rules";

fn read_rule(row: &Row<'_>) -> rusqlite::Result<MailRule> {
    Ok(MailRule {
        id: row.get(0)?,
        spec: RuleSpec {
            name: row.get(1)?,
            enabled: row.get(2)?,
            account_id: row.get(3)?,
            sender_contains: row.get(4)?,
            subject_contains: row.get(5)?,
            actions: RuleActions {
                mark_read: row.get(6)?,
                star: row.get(7)?,
                archive: row.get(8)?,
                mute_notification: row.get(9)?,
            },
        },
    })
}

impl RuleSpec {
    fn normalize(&mut self) -> Result<()> {
        fn field(value: Option<String>) -> Result<Option<String>> {
            let value = value.unwrap_or_default().trim().to_owned();
            if value.chars().count() > 256 || value.chars().any(char::is_control) {
                return Err(Error::invalid("规则关键词最多 256 字，不能包含控制字符"));
            }
            Ok((!value.is_empty()).then_some(value))
        }
        self.name = self.name.trim().to_owned();
        if self.name.is_empty()
            || self.name.chars().count() > 100
            || self.name.chars().any(char::is_control)
        {
            return Err(Error::invalid("规则名称必须包含 1 到 100 个可见字符"));
        }
        self.sender_contains = field(self.sender_contains.take())?;
        self.subject_contains = field(self.subject_contains.take())?;
        if self.actions == RuleActions::default() {
            return Err(Error::invalid("邮件规则至少需要一种动作"));
        }
        Ok(())
    }
}

struct CompiledRule {
    account: Option<String>,
    sender: Option<String>,
    subject: Option<String>,
    actions: RuleActions,
}

pub(crate) struct RuleSet(Vec<CompiledRule>);

impl RuleSet {
    pub(crate) fn load(db: &Connection, account_id: Option<&str>) -> Result<Self> {
        let mut statement = db.prepare(&format!(
            "{RULES} WHERE enabled=1 AND (?1 IS NULL OR account_id IS NULL OR account_id=?1)"
        ))?;
        let rows = statement.query_map([account_id], read_rule)?;
        let rules = rows
            .map(|row| {
                let spec = row?.spec;
                Ok(CompiledRule {
                    account: spec.account_id,
                    sender: spec.sender_contains.map(|text| text.to_lowercase()),
                    subject: spec.subject_contains.map(|text| text.to_lowercase()),
                    actions: spec.actions,
                })
            })
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self(rules))
    }

    pub(crate) fn for_message(
        &self,
        account_id: &str,
        sender: &str,
        email: &str,
        subject: &str,
    ) -> RuleActions {
        let mut actions = RuleActions::default();
        if self.0.is_empty() {
            return actions;
        }
        let sender = sender.to_lowercase();
        let email = email.to_lowercase();
        let subject = subject.to_lowercase();
        for rule in &self.0 {
            if rule.account.as_deref().is_none_or(|id| id == account_id)
                && rule
                    .sender
                    .as_deref()
                    .is_none_or(|keyword| sender.contains(keyword) || email.contains(keyword))
                && rule
                    .subject
                    .as_deref()
                    .is_none_or(|keyword| subject.contains(keyword))
            {
                actions.merge(rule.actions);
            }
        }
        actions
    }
}

pub(crate) fn is_received(remote_role: &str) -> bool {
    !matches!(remote_role, "sent" | "drafts" | "trash")
}

pub(crate) fn apply(db: &Connection, id: i64, actions: RuleActions) -> Result<bool> {
    if !(actions.mark_read || actions.star || actions.archive) {
        return Ok(false);
    }
    Ok(db
        .prepare_cached(
            "UPDATE messages SET
            unread=CASE WHEN ?2 THEN 0 ELSE unread END, rule_read=rule_read OR ?2,
            starred=starred OR ?3, rule_star=rule_star OR ?3, local_archive=local_archive OR ?4
         WHERE id=?1 AND ((?2 AND (unread OR NOT rule_read))
                         OR (?3 AND (NOT starred OR NOT rule_star))
                         OR (?4 AND NOT local_archive))",
        )?
        .execute(params![
            id,
            actions.mark_read,
            actions.star,
            actions.archive
        ])?
        != 0)
}

impl Database {
    pub(crate) fn list_rules(&self) -> Result<Vec<MailRule>> {
        let db = self.lock()?;
        let mut statement = db.prepare(&format!("{RULES} ORDER BY id"))?;
        let rows = statement.query_map([], read_rule)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn save_rule(&self, request: SaveRule) -> Result<MailRule> {
        let SaveRule { id, mut spec } = request;
        spec.normalize()?;
        let db = self.lock()?;
        if let Some(account_id) = &spec.account_id {
            if db
                .query_row("SELECT 1 FROM accounts WHERE id=?1", [account_id], |_| {
                    Ok(())
                })
                .optional()?
                .is_none()
            {
                return Err(Error::invalid("找不到规则指定的邮箱账号"));
            }
        }
        let args = params![
            id,
            spec.name,
            spec.enabled,
            spec.account_id,
            spec.sender_contains,
            spec.subject_contains,
            spec.actions.mark_read,
            spec.actions.star,
            spec.actions.archive,
            spec.actions.mute_notification,
        ];
        let id = if let Some(id) = id {
            if db.execute(
                "UPDATE mail_rules SET name=?2,enabled=?3,account_id=?4,sender_contains=?5,
                    subject_contains=?6,mark_read=?7,star=?8,archive=?9,mute_notification=?10
                 WHERE id=?1",
                args,
            )? == 0
            {
                return Err(Error::invalid("找不到此邮件规则"));
            }
            id
        } else {
            db.execute(
                "INSERT INTO mail_rules (id,name,enabled,account_id,sender_contains,subject_contains,
                                         mark_read,star,archive,mute_notification)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                args,
            )?;
            db.last_insert_rowid()
        };
        Ok(MailRule { id, spec })
    }

    pub(crate) fn delete_rule(&self, id: i64) -> Result<()> {
        if self
            .lock()?
            .execute("DELETE FROM mail_rules WHERE id=?1", [id])?
            == 0
        {
            return Err(Error::invalid("找不到此邮件规则"));
        }
        Ok(())
    }

    pub(crate) fn apply_rules_now(&self, account_id: Option<&str>) -> Result<ApplyResult> {
        if let Some(id) = account_id {
            self.account(id)?;
        }
        let mut db = self.lock()?;
        let tx = db.transaction()?;
        let rules = RuleSet::load(&tx, account_id)?;
        let mut result = ApplyResult::default();
        if !rules.0.is_empty() {
            let mut last_id = 0;
            let mut statement = tx.prepare(
                "SELECT id,account_id,sender,sender_email,subject,remote_role
                 FROM messages WHERE id>?1 AND folder_id IS NOT NULL
                     AND (?2 IS NULL OR account_id=?2)
                 ORDER BY id LIMIT 256",
            )?;
            loop {
                let rows = statement.query_map(params![last_id, account_id], |row| {
                    let role: String = row.get(5)?;
                    let actions = if is_received(&role) {
                        rules.for_message(
                            row.get_ref(1)?.as_str()?,
                            row.get_ref(2)?.as_str()?,
                            row.get_ref(3)?.as_str()?,
                            row.get_ref(4)?.as_str()?,
                        )
                    } else {
                        RuleActions::default()
                    };
                    Ok((row.get::<_, i64>(0)?, actions))
                })?;
                let batch = rows.collect::<rusqlite::Result<Vec<_>>>()?;
                if batch.is_empty() {
                    break;
                }
                for (id, actions) in batch {
                    last_id = id;
                    if actions != RuleActions::default() {
                        result.matched += 1;
                        result.changed += usize::from(apply(&tx, id, actions)?);
                    }
                }
            }
        }
        tx.commit()?;
        Ok(result)
    }
}
