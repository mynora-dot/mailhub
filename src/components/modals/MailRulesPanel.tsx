import { useEffect, useState } from "react";
import { Play, Plus, Trash2 } from "lucide-react";
import {
  applyRulesNow,
  deleteRule,
  ipcError,
  isTauriRuntime,
  listRules,
  saveRule,
} from "@/services/ipc";
import type { MailRule, RuleActions } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";

const desktop = isTauriRuntime();
const fieldClass =
  "w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1.5 text-[12.5px] outline-none focus:border-[var(--accent)]";

const DEMO_RULES: MailRule[] = [
  {
    id: 1,
    name: "电子账单自动标星",
    enabled: true,
    accountId: null,
    senderContains: null,
    subjectContains: "账单",
    actions: { markRead: false, star: true, archive: false, muteNotification: false },
  },
  {
    id: 2,
    name: "营销推广静音并归档",
    enabled: true,
    accountId: null,
    senderContains: "promo@",
    subjectContains: "优惠",
    actions: { markRead: true, star: false, archive: true, muteNotification: true },
  },
];

const EMPTY_ACTIONS: RuleActions = {
  markRead: false,
  star: false,
  archive: false,
  muteNotification: false,
};

export function MailRulesPanel() {
  const accounts = useMailStore((s) => s.accounts);
  const showToast = useMailStore((s) => s.showToast);

  const [rules, setRules] = useState<MailRule[]>(desktop ? [] : DEMO_RULES);
  const [loading, setLoading] = useState(desktop);
  const [busy, setBusy] = useState(false);

  // Form state
  const [editing, setEditing] = useState(false);
  const [editId, setEditId] = useState<number | undefined>(undefined);
  const [name, setName] = useState("");
  const [accountId, setAccountId] = useState<string>("");
  const [senderContains, setSenderContains] = useState("");
  const [subjectContains, setSubjectContains] = useState("");
  const [actions, setActions] = useState<RuleActions>(EMPTY_ACTIONS);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    setLoading(true);
    void listRules()
      .then((items) => {
        if (active) setRules(items);
      })
      .catch((err) => {
        if (active) showToast(ipcError(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [showToast]);

  const startNew = () => {
    setEditId(undefined);
    setName("");
    setAccountId("");
    setSenderContains("");
    setSubjectContains("");
    setActions({ ...EMPTY_ACTIONS, muteNotification: true });
    setEditing(true);
  };

  const startEdit = (rule: MailRule) => {
    setEditId(rule.id);
    setName(rule.name);
    setAccountId(rule.accountId ?? "");
    setSenderContains(rule.senderContains ?? "");
    setSubjectContains(rule.subjectContains ?? "");
    setActions({ ...rule.actions });
    setEditing(true);
  };

  const handleSave = async () => {
    const trimmedName = name.trim();
    if (!trimmedName) {
      showToast("请填写规则名称");
      return;
    }
    if (!actions.markRead && !actions.star && !actions.archive && !actions.muteNotification) {
      showToast("请至少勾选一项执行动作");
      return;
    }
    setBusy(true);
    try {
      const payload = {
        id: editId,
        name: trimmedName,
        enabled: true,
        accountId: accountId || null,
        senderContains: senderContains.trim() || null,
        subjectContains: subjectContains.trim() || null,
        actions,
      };
      if (desktop) {
        const saved = await saveRule(payload);
        setRules((prev) =>
          editId ? prev.map((r) => (r.id === saved.id ? saved : r)) : [saved, ...prev],
        );
      } else {
        const saved: MailRule = {
          id: editId ?? Date.now(),
          name: payload.name,
          enabled: true,
          accountId: payload.accountId,
          senderContains: payload.senderContains,
          subjectContains: payload.subjectContains,
          actions: { ...actions },
        };
        setRules((prev) =>
          editId ? prev.map((r) => (r.id === saved.id ? saved : r)) : [saved, ...prev],
        );
      }
      setEditing(false);
      showToast(editId ? "规则已更新" : "已新增邮件规则");
    } catch (err) {
      showToast(ipcError(err));
    } finally {
      setBusy(false);
    }
  };

  const handleToggle = async (rule: MailRule) => {
    setBusy(true);
    try {
      const next = { ...rule, enabled: !rule.enabled };
      if (desktop) {
        const saved = await saveRule(next);
        setRules((prev) => prev.map((r) => (r.id === saved.id ? saved : r)));
      } else {
        setRules((prev) => prev.map((r) => (r.id === rule.id ? next : r)));
      }
    } catch (err) {
      showToast(ipcError(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (id: number) => {
    setBusy(true);
    try {
      if (desktop) await deleteRule(id);
      setRules((prev) => prev.filter((r) => r.id !== id));
      showToast("已删除规则");
    } catch (err) {
      showToast(ipcError(err));
    } finally {
      setBusy(false);
    }
  };

  const handleApplyNow = async () => {
    setBusy(true);
    try {
      if (desktop) {
        const res = await applyRulesNow();
        showToast(`规则执行完成：匹配 ${res.matched} 封，更新 ${res.changed} 封`);
      } else {
        showToast("预览模式：已对当前收件箱执行启用中的规则");
      }
    } catch (err) {
      showToast(ipcError(err));
    } finally {
      setBusy(false);
    }
  };

  const actionBadges = (a: RuleActions) => {
    const tags: string[] = [];
    if (a.markRead) tags.push("标已读");
    if (a.star) tags.push("标星");
    if (a.archive) tags.push("归档");
    if (a.muteNotification) tags.push("静音通知");
    return tags;
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="text-[11.5px] text-[var(--text-muted)]">
          新邮件入库时自动匹配执行（纯本地规则，不改服务端私有文件夹）
        </div>
        <div className="flex gap-1.5">
          <button
            type="button"
            disabled={busy || rules.length === 0}
            onClick={() => void handleApplyNow()}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-1 text-[11.5px] hover:bg-[var(--bg-hover)] disabled:opacity-50"
          >
            <Play className="h-3 w-3" />
            <span>立即应用</span>
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={startNew}
            className="inline-flex cursor-pointer items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1 text-[11.5px] font-medium text-white hover:brightness-95 disabled:opacity-50"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>新建规则</span>
          </button>
        </div>
      </div>

      {editing && (
        <div className="flex flex-col gap-2.5 rounded-xl border border-[var(--accent)]/40 bg-[var(--bg-subtle)] p-3">
          <div className="text-[12.5px] font-bold">
            {editId ? "编辑规则" : "新建自动规则"}
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-[11.5px] font-semibold text-[var(--text-secondary)]">
                规则名称
              </label>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="如：营销邮件自动静音归档"
                className={fieldClass}
              />
            </div>
            <div>
              <label className="mb-1 block text-[11.5px] font-semibold text-[var(--text-secondary)]">
                适用账号
              </label>
              <select
                value={accountId}
                onChange={(e) => setAccountId(e.target.value)}
                className={fieldClass}
              >
                <option value="">全部邮箱账号</option>
                {accounts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name} ({a.email})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-[11.5px] font-semibold text-[var(--text-secondary)]">
                发件人包含（选填）
              </label>
              <input
                value={senderContains}
                onChange={(e) => setSenderContains(e.target.value)}
                placeholder="如：noreply@、github.com"
                className={fieldClass}
              />
            </div>
            <div>
              <label className="mb-1 block text-[11.5px] font-semibold text-[var(--text-secondary)]">
                主题包含（选填）
              </label>
              <input
                value={subjectContains}
                onChange={(e) => setSubjectContains(e.target.value)}
                placeholder="如：账单、发票、促销"
                className={fieldClass}
              />
            </div>
          </div>

          <div>
            <div className="mb-1.5 text-[11.5px] font-semibold text-[var(--text-secondary)]">
              匹配后执行动作（至少选一项）
            </div>
            <div className="flex flex-wrap gap-3 text-[12px]">
              {(
                [
                  ["markRead", "自动标为已读"],
                  ["star", "自动标星"],
                  ["archive", "自动归档"],
                  ["muteNotification", "静音通知"],
                ] as [keyof RuleActions, string][]
              ).map(([key, label]) => (
                <label key={key} className="flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={actions[key]}
                    onChange={(e) =>
                      setActions((prev) => ({ ...prev, [key]: e.target.checked }))
                    }
                    className="accent-[var(--accent)]"
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>
          </div>

          <div className="flex justify-end gap-1.5 pt-1">
            <button
              type="button"
              onClick={() => setEditing(false)}
              className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-1 text-[11.5px] hover:bg-[var(--bg-hover)]"
            >
              取消
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleSave()}
              className="cursor-pointer rounded-md bg-[var(--accent)] px-3 py-1 text-[11.5px] font-medium text-white hover:brightness-95 disabled:opacity-50"
            >
              保存规则
            </button>
          </div>
        </div>
      )}

      {loading ? (
        <div className="py-8 text-center text-[12px] text-[var(--text-muted)]">
          正在加载规则...
        </div>
      ) : rules.length === 0 ? (
        <div className="rounded-xl border border-dashed border-[var(--border)] py-8 text-center text-[12px] text-[var(--text-muted)]">
          暂未配置邮件规则，点击右上角「新建规则」开始自动化整理收件箱
        </div>
      ) : (
        <div className="flex flex-col divide-y divide-[var(--border)] rounded-xl border border-[var(--border)] bg-[var(--bg-panel)]">
          {rules.map((rule) => {
            const acc = accounts.find((a) => a.id === rule.accountId);
            const conds = [
              acc ? `账号: ${acc.name}` : "全部账号",
              rule.senderContains ? `发件人含「${rule.senderContains}」` : null,
              rule.subjectContains ? `主题含「${rule.subjectContains}」` : null,
            ].filter(Boolean);

            return (
              <div
                key={rule.id}
                className="flex items-start justify-between gap-3 px-3 py-2.5"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={rule.enabled}
                      disabled={busy}
                      onChange={() => void handleToggle(rule)}
                      className="cursor-pointer accent-[var(--accent)]"
                    />
                    <span
                      className={`truncate text-[12.5px] font-semibold ${
                        rule.enabled ? "" : "text-[var(--text-muted)] line-through"
                      }`}
                    >
                      {rule.name}
                    </span>
                  </div>
                  <div className="mt-0.5 pl-5 text-[11px] text-[var(--text-muted)]">
                    {conds.join(" · ")}
                  </div>
                  <div className="mt-1.5 flex flex-wrap gap-1 pl-5">
                    {actionBadges(rule.actions).map((tag) => (
                      <span
                        key={tag}
                        className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--accent)]"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => startEdit(rule)}
                    className="cursor-pointer rounded border border-[var(--border)] px-2 py-0.5 text-[11px] hover:bg-[var(--bg-hover)]"
                  >
                    编辑
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleDelete(rule.id)}
                    title="删除规则"
                    className="cursor-pointer rounded border border-red-500/30 bg-[var(--danger-soft)] p-1 text-[var(--danger)] hover:brightness-95"
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
