import { useEffect, useState } from "react";
import { ExternalLink, X } from "lucide-react";
import { PROVIDER_PRESETS, detectLocalProvider, getAuthCodeGuide } from "@/data/providers";
import { detectProviderIpc, ipcError, isTauriRuntime, testAccountConnectionIpc } from "@/services/ipc";
import type { DetectedPreset } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";
import type { AccountGroup, ProviderPreset } from "@/types/mail";

const desktop = isTauriRuntime();
const fieldClass = "w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]";
const serverFields = [["imapHost", "IMAP 主机"], ["imapPort", "IMAP 端口"], ["smtpHost", "SMTP 主机"], ["smtpPort", "SMTP 端口"]] as const;

export function AddAccountModal() {
  const open = useMailStore((s) => s.addAccountOpen);
  const form = useMailStore((s) => s.accountForm);
  const account = useMailStore((s) => s.accounts.find((item) => item.id === s.accountForm?.id));
  const setModal = useMailStore((s) => s.setModal);
  const addAccount = useMailStore((s) => s.addAccount);
  const reauthAccount = useMailStore((s) => s.reauthAccount);
  const updateAccount = useMailStore((s) => s.updateAccount);
  const showToast = useMailStore((s) => s.showToast);

  const [email, setEmail] = useState("");
  const [name, setName] = useState("");
  const [group, setGroup] = useState<AccountGroup>("国内常用");
  const [password, setPassword] = useState("");
  const [useProxy, setUseProxy] = useState(false);
  const [color, setColor] = useState("#2563eb");
  const [preset, setPreset] = useState<DetectedPreset>(PROVIDER_PRESETS[0]);
  const [detectedFor, setDetectedFor] = useState("");
  const [manual, setManual] = useState(false);
  const [servers, setServers] = useState<Partial<Record<(typeof serverFields)[number][0], string>>>({});
  const [sendId, setSendId] = useState<boolean>();
  const [connecting, setConnecting] = useState(false);

  useEffect(() => {
    setPassword("");
    if (!open) return;
    const target = useMailStore.getState().accounts.find((item) => item.id === form?.id);
    setEmail(target?.email ?? (desktop ? "" : PROVIDER_PRESETS[0].defaultEmail));
    setName(target?.name ?? (desktop ? "" : "网易 163（备用）"));
    setGroup(target?.group ?? "国内常用");
    setUseProxy(target?.useProxy ?? false);
    setColor(target?.color ?? "#2563eb");
    if (!desktop && !form) setPassword("DEMOAUTHCODE163");
    setManual(false);
    setServers({});
    setSendId(undefined);
  }, [open, form]);

  useEffect(() => {
    if (!open || form || manual) return;
    let active = true;
    setPreset(detectLocalProvider(email));
    detectProviderIpc(email).then((detected) => {
      if (!active) return;
      setPreset(detected);
      setGroup(detected.group);
      setUseProxy(detected.group === "海外邮箱");
      setDetectedFor(email);
    });
    return () => {
      active = false;
    };
  }, [email, open, form, manual]);

  if (!open) return null;

  const editing = form?.mode === "edit";
  const reauth = form?.mode === "reauth";
  const custom = !form && (manual || preset.id === "custom");
  const config = account?.config ?? preset;
  const isOauth = !custom && config.authType === "oauth2";
  const authGuide = !editing && !isOauth && !custom ? getAuthCodeGuide(email, preset.id) : null;
  const serverValue = (key: (typeof serverFields)[number][0]) => servers[key] ?? String(preset[key]);
  const requiresImapId = custom ? sendId ?? preset.requiresImapId : config.requiresImapId;
  const close = () => { if (!connecting) setModal("addAccount", false); };

  const openGuideUrl = async (url: string) => {
    if (isTauriRuntime()) {
      try {
        const { openUrl } = await import("@tauri-apps/plugin-opener");
        await openUrl(url);
        return;
      } catch {
        // Fallback to browser open
      }
    }
    window.open(url, "_blank", "noopener,noreferrer");
  };

  const handlePickPreset = (p: ProviderPreset) => {
    setManual(p.id === "custom");
    setServers({});
    setSendId(undefined);
    setPreset(p);
    if (p.id !== "custom" || !email) setEmail(p.defaultEmail);
    setName(p.name);
    setGroup(p.group);
    setUseProxy(p.group === "海外邮箱");
  };

  const handleConnect = async () => {
    const trimmed = email.trim();
    if (!form && !trimmed.includes("@")) {
      showToast("请输入有效的邮箱地址");
      return;
    }
    setConnecting(true);
    try {
      if (form) {
        if (editing) {
          await updateAccount(form.id, { name, group, color, useProxy });
          showToast("账号设置已保存");
        } else {
          await reauthAccount(form.id, isOauth ? undefined : password);
        }
        setModal("addAccount", false);
        return;
      }
      const imapPort = Number(custom ? serverValue("imapPort") : preset.imapPort);
      const smtpPort = Number(custom ? serverValue("smtpPort") : preset.smtpPort);
      if ([imapPort, smtpPort].some((port) => !Number.isInteger(port) || port < 1 || port > 65535)) {
        showToast("IMAP 和 SMTP 端口须为 1 到 65535 的整数");
        return;
      }
      const authType = custom ? "password" : preset.authType;
      const res = await testAccountConnectionIpc({
        email: trimmed,
        imapHost: custom ? serverValue("imapHost") : preset.imapHost,
        imapPort,
        imapSecurity: custom ? undefined : preset.imapSecurity,
        imapUsername: custom ? undefined : preset.imapUsername,
        smtpHost: custom ? serverValue("smtpHost") : preset.smtpHost,
        smtpPort,
        smtpSecurity: custom ? undefined : preset.smtpSecurity,
        authType,
        oauthProvider: custom ? undefined : preset.oauthProvider,
        requiresImapId,
        useProxy,
        password: isOauth ? undefined : password,
      });
      if (!res.ok) {
        showToast(res.message);
        return;
      }
      const added = await addAccount({
        id: `acc_${Date.now()}`,
        name: name.trim() || trimmed.split("@")[0],
        email: trimmed,
        color: preset.color,
        group,
        protocol:
          isOauth
            ? "OAuth2 PKCE"
            : requiresImapId
              ? "IMAP (RFC2971 ID)"
              : "IMAP + 授权码",
        status: "ok",
        useProxy,
      }, res.setupId);
      if (added) setModal("addAccount", false);
    } catch (err) {
      showToast(ipcError(err));
    } finally {
      setConnecting(false);
    }
  };

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && close()}
      className="fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 p-2 backdrop-blur-[2px] sm:items-center sm:p-5"
    >
      <div className="flex max-h-[88vh] w-full max-w-[580px] flex-col overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4.5 py-3.5 text-[14.5px] font-bold">
          <span>{editing ? "编辑邮箱账号" : reauth ? "重新验证邮箱账号" : "添加邮箱账号（ISPDB + 国内预设智能识别）"}</span>
          <button
            type="button"
            onClick={close}
            className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex flex-col gap-3.5 overflow-y-auto px-4.5 py-4">
          {!form && <div>
            <label className="mb-1.5 block text-[12px] font-semibold text-[var(--text-secondary)]">
              快捷选择服务商模板
            </label>
            <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
              {PROVIDER_PRESETS.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  disabled={connecting}
                  onClick={() => handlePickPreset(p)}
                  className={`flex cursor-pointer items-center gap-1.5 rounded-lg border px-2 py-1.5 text-[11.5px] font-medium transition ${
                    preset.id === p.id
                      ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                      : "border-[var(--border)] bg-[var(--bg-subtle)] hover:border-[var(--border-strong)]"
                  }`}
                >
                  <span
                    className="h-2 w-2 shrink-0 rounded-full"
                    style={{ backgroundColor: p.color }}
                  />
                  <span className="truncate">{p.name}</span>
                </button>
              ))}
            </div>
          </div>}

          <div className="grid grid-cols-2 gap-2.5">
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                邮箱地址
              </label>
              <input
                value={email}
                readOnly={!!form || connecting}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="输入任意邮箱自动匹配..."
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
              />
            </div>
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                备注名称
              </label>
              <input
                value={name}
                readOnly={reauth || connecting}
                onChange={(e) => setName(e.target.value)}
                placeholder="如：公司主邮箱"
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2.5">
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                归属分组
              </label>
              <select
                value={group}
                disabled={reauth || connecting}
                onChange={(e) => setGroup(e.target.value as AccountGroup)}
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
              >
                <option value="国内常用">国内常用</option>
                <option value="工作企业邮">工作企业邮</option>
                <option value="海外邮箱">海外邮箱</option>
              </select>
            </div>

            <div className="flex items-end pb-2">
              <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
                <input
                  type="checkbox"
                  checked={useProxy}
                  disabled={reauth || connecting}
                  onChange={(e) => setUseProxy(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                <span>此账号走代理连接（海外邮箱推荐）</span>
              </label>
            </div>
          </div>

          <div className="rounded-lg border border-[var(--border)] bg-[var(--bg-subtle)] p-3 text-[12px] leading-relaxed text-[var(--text-secondary)]">
            <div>
              ✅ 已识别：<b>{form ? account?.protocol : preset.name}</b>
            </div>
            {custom ? (
              <>
                <div className="grid grid-cols-2 gap-2.5">
                  {serverFields.map(([key, label]) => (
                    <label key={key}>
                      {label}
                      <input value={serverValue(key)} readOnly={connecting}
                        inputMode={key.endsWith("Port") ? "numeric" : "text"}
                        onChange={(e) => setServers({ ...servers, [key]: e.target.value })}
                        className={fieldClass} />
                    </label>
                  ))}
                </div>
                <label className="mt-1 flex items-center gap-2">
                  <input type="checkbox" checked={requiresImapId} disabled={connecting}
                    onChange={(e) => setSendId(e.target.checked)} className="accent-[var(--accent)]" />
                  发送 RFC 2971 IMAP ID
                </label>
              </>
            ) : (
              <div className="mt-1 font-mono text-[11.5px]">
                IMAP: {config.imapHost}:{config.imapPort} · SMTP: {config.smtpHost}:{config.smtpPort}
              </div>
            )}
            {!custom && requiresImapId && (
              <div className="mt-1 text-[var(--success)]">
                🛡️ 已自动启用 RFC 2971 IMAP ID 握手，避免网易 Unsafe Login 拦截
              </div>
            )}
            {editing ? (
              <label className="mt-1 flex items-center gap-2">
                账号色标
                <input type="color" value={color} disabled={connecting} onChange={(e) => setColor(e.target.value)} />
              </label>
            ) : (
              <div className="mt-1.5 text-[11.5px] text-[var(--text-muted)]">
                {authGuide ? (
                  <div className="space-y-1.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-semibold text-[var(--text-secondary)]">
                        📋 3 步获取客户端授权码（一次配置永久生效）：
                      </span>
                      <button
                        type="button"
                        onClick={() => void openGuideUrl(authGuide.url)}
                        className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-[var(--accent)]/35 bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent)] hover:brightness-95"
                      >
                        <span>{authGuide.buttonLabel}</span>
                        <ExternalLink className="h-3 w-3" />
                      </button>
                    </div>
                    <ol className="list-decimal space-y-0.5 pl-4 text-[11.5px] text-[var(--text-secondary)]">
                      {authGuide.steps.map((step, i) => (
                        <li key={i}>{step}</li>
                      ))}
                    </ol>
                  </div>
                ) : (
                  <div>
                    💡 {custom ? "端口 143 / 25 / 587 使用 STARTTLS，其余端口使用 TLS。" : (reauth
                      ? (isOauth ? "请在浏览器中选择上方账号并完成授权。" : "请填写新的客户端授权码或密码。")
                      : preset.authGuide)}
                  </div>
                )}
              </div>
            )}
          </div>

          {!editing && !isOauth && (
            <div>
              <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                {!custom && config.authType === "auth_code"
                  ? "客户端授权码（非登录密码）"
                  : "邮箱密码 / 安全密码"}
              </label>
              <input
                type="password"
                autoComplete="off"
                value={password}
                readOnly={connecting}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="粘贴 IMAP/SMTP 授权码..."
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]"
              />
            </div>
          )}
        </div>

        <div className="flex justify-end gap-2 border-t border-[var(--border)] bg-[var(--bg-subtle)] px-4.5 py-3">
          <button
            type="button"
            onClick={close}
            className="cursor-pointer rounded-md border border-[var(--border)] bg-[var(--bg-panel)] px-3 py-1.5 text-[12px] hover:bg-[var(--bg-hover)]"
          >
            取消
          </button>
          <button
            type="button"
            disabled={connecting || (!form && !manual && detectedFor !== email)}
            onClick={handleConnect}
            className="cursor-pointer rounded-md bg-[var(--accent)] px-3.5 py-1.5 text-[12px] font-medium text-white hover:brightness-95 disabled:opacity-60"
          >
            {connecting
              ? (editing ? "保存中..." : "连接校验中...")
              : editing ? "保存账号"
              : isOauth
                ? "前往浏览器 OAuth2 授权"
                : reauth ? "重新验证" : "测试并接入邮箱"}
          </button>
        </div>
      </div>
    </div>
  );
}
