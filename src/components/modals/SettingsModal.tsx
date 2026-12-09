import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { MailRulesPanel } from "@/components/modals/MailRulesPanel";
import { AI_PRESETS, getAiConfig, ipcError, isTauriRuntime, saveAiConfig } from "@/services/ipc";
import type { AiConfigView, AiProvider } from "@/services/ipc";
import { useMailStore } from "@/store/useMailStore";

type TabId = "appearance" | "accounts" | "rules" | "privacy" | "ai";

const ACCENTS = ["#2563eb", "#6366f1", "#16a34a", "#ea580c", "#e11d48"];
const desktop = isTauriRuntime();
const textField = "w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[13px] outline-none focus:border-[var(--accent)]";
const accountButton = "cursor-pointer rounded border border-[var(--border)] px-2 py-0.5 text-[11px] hover:bg-[var(--bg-hover)]";

function aiDefaults(provider: AiProvider): AiConfigView {
  const { baseUrl, model } = AI_PRESETS[provider];
  return { provider, baseUrl, model, useProxy: false, hasApiKey: false };
}

export function SettingsModal() {
  const open = useMailStore((s) => s.settingsOpen);
  const setModal = useMailStore((s) => s.setModal);
  const accounts = useMailStore((s) => s.accounts);
  const removeAccount = useMailStore((s) => s.removeAccount);
  const editAccount = useMailStore((s) => s.editAccount);
  const fixAccountAuth = useMailStore((s) => s.fixAccountAuth);
  const setAccountProxy = useMailStore((s) => s.setAccountProxy);
  const accent = useMailStore((s) => s.accent);
  const setAccent = useMailStore((s) => s.setAccent);
  const toggleTheme = useMailStore((s) => s.toggleTheme);
  const density = useMailStore((s) => s.density);
  const toggleDensity = useMailStore((s) => s.toggleDensity);
  const layout = useMailStore((s) => s.layout);
  const toggleLayout = useMailStore((s) => s.toggleLayout);
  const proxyUrl = useMailStore((s) => s.proxyUrl);
  const setProxyUrl = useMailStore((s) => s.setProxyUrl);
  const appPrefs = useMailStore((s) => s.appPrefs);
  const setAppPreferences = useMailStore((s) => s.setAppPreferences);
  const aiProvider = useMailStore((s) => s.aiProvider);
  const setAiProvider = useMailStore((s) => s.setAiProvider);
  const showToast = useMailStore((s) => s.showToast);

  const [tab, setTab] = useState<TabId>("appearance");
  const [proxyText, setProxyText] = useState(proxyUrl);
  const proxyTouched = useRef(false);
  const [proxyBusy, setProxyBusy] = useState(false);
  const [ai, setAi] = useState<AiConfigView>(() => aiDefaults("deepseek"));
  const [aiStatus, setAiStatus] = useState<"idle" | "ready" | "error">("idle");
  const [apiKey, setApiKey] = useState("");
  const [clearApiKey, setClearApiKey] = useState(false);
  const [aiDirty, setAiDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open || !proxyTouched.current) setProxyText(proxyUrl);
    if (!open) proxyTouched.current = false;
  }, [open, proxyUrl]);

  useEffect(() => {
    if (!open) {
      setAiStatus("idle");
      setAiDirty(false);
      setApiKey("");
      setClearApiKey(false);
      return;
    }
    if (!desktop || tab !== "ai" || aiStatus !== "idle") return;
    let active = true;
    void getAiConfig().then((value) => {
      if (!active) return;
      setAi(value);
      setAiStatus("ready");
    }).catch(() => {
      if (active) setAiStatus("error");
    });
    return () => { active = false; };
  }, [open, tab, aiStatus]);

  if (!open) return null;

  const commitProxy = () => proxyTouched.current ? setProxyUrl(proxyText.trim()) : Promise.resolve();

  const close = () => { if (!saving) setModal("settings", false); };

  const finish = async () => {
    setSaving(true);
    try {
      await commitProxy();
      if (desktop && aiDirty) {
        const { provider, baseUrl, model, useProxy } = ai;
        await saveAiConfig({ provider, baseUrl, model, useProxy }, apiKey.trim(), clearApiKey);
      }
      setModal("settings", false);
      showToast("设置已保存");
    } catch (error) {
      showToast(ipcError(error));
    } finally {
      setSaving(false);
    }
  };

  const changeProxy = async (id: string, enabled: boolean) => {
    setProxyBusy(true);
    try { await setAccountProxy(id, enabled); }
    catch (error) { showToast(ipcError(error)); }
    finally { setProxyBusy(false); }
  };

  return (
    <div
      onClick={(e) => e.target === e.currentTarget && close()}
      className="fixed inset-0 z-50 flex items-end justify-center bg-slate-950/50 p-2 backdrop-blur-[2px] sm:items-center sm:p-5"
    >
      <div className="flex max-h-[88vh] w-full max-w-[660px] flex-col overflow-hidden rounded-[14px] border border-[var(--border)] bg-[var(--bg-panel)] shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4.5 py-3.5 text-[14.5px] font-bold">
          <span>⚙️ MailHub 设置中心</span>
          <button
            type="button"
            onClick={close}
            className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="grid min-h-[340px] grid-cols-1 gap-4 overflow-y-auto p-4 sm:grid-cols-[150px_1fr] sm:p-4.5">
          <div className="flex flex-row gap-1 overflow-x-auto border-b border-[var(--border)] pb-2 sm:flex-col sm:border-r sm:border-b-0 sm:pr-3 sm:pb-0">
            {(
              [
                ["appearance", "🎨 外观与布局"],
                ["accounts", "📬 账号与同步"],
                ["rules", "⚡ 邮件规则"],
                ["privacy", "🛡️ 隐私与代理"],
                ["ai", "✨ AI 助手"],
              ] as [TabId, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => setTab(id)}
                className={`cursor-pointer rounded-lg px-2.5 py-2 text-left text-[12.5px] transition ${
                  tab === id
                    ? "bg-[var(--bg-active)] font-semibold text-[var(--accent)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="flex flex-col">
            {tab === "appearance" && (
              <>
                <div className="flex items-center justify-between border-b border-[var(--border)] py-3">
                  <div>
                    <div className="font-semibold">主题模式</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      支持浅色与暗黑模式实时切换
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={toggleTheme}
                    className="cursor-pointer rounded-md border border-[var(--border)] px-3 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
                  >
                    切换主题
                  </button>
                </div>

                <div className="flex items-center justify-between border-b border-[var(--border)] py-3">
                  <div>
                    <div className="font-semibold">主题强调色</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      自定义全局主色调
                    </div>
                  </div>
                  <div className="flex gap-2">
                    {ACCENTS.map((c) => (
                      <button
                        key={c}
                        type="button"
                        onClick={() => setAccent(c)}
                        className={`h-6 w-6 cursor-pointer rounded-full border-2 transition ${
                          accent === c
                            ? "scale-110 border-[var(--text-primary)]"
                            : "border-transparent"
                        }`}
                        style={{ backgroundColor: c }}
                      />
                    ))}
                  </div>
                </div>

                <div className="flex items-center justify-between border-b border-[var(--border)] py-3">
                  <div>
                    <div className="font-semibold">列表信息密度</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      当前：{density === "compact" ? "紧凑" : "舒适"}
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={toggleDensity}
                    className="cursor-pointer rounded-md border border-[var(--border)] px-3 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
                  >
                    切换密度
                  </button>
                </div>

                <div className="flex items-center justify-between border-b border-[var(--border)] py-3">
                  <div>
                    <div className="font-semibold">阅读窗格位置</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      三栏左右分栏或上下分栏
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={toggleLayout}
                    className="cursor-pointer rounded-md border border-[var(--border)] px-3 py-1 text-[12px] hover:bg-[var(--bg-hover)]"
                  >
                    {layout === "right" ? "切为上下分栏" : "切为左右三栏"}
                  </button>
                </div>

                <div className="flex items-center justify-between border-b border-[var(--border)] py-3">
                  <div>
                    <div className="font-semibold">关闭窗口最小化到托盘</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      关闭主窗口时保持后台同步，点击托盘图标恢复
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={appPrefs.closeToTray}
                    onChange={(e) => {
                      void setAppPreferences({ closeToTray: e.target.checked }).catch((err) =>
                        showToast(ipcError(err)),
                      );
                    }}
                    className="h-4 w-4 cursor-pointer accent-[var(--accent)]"
                  />
                </div>

                <div className="flex items-center justify-between py-3">
                  <div>
                    <div className="font-semibold">开启新邮件系统通知</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      收到新邮件时发送桌面通知（短时间多封自动合并）
                    </div>
                  </div>
                  <input
                    type="checkbox"
                    checked={appPrefs.notificationsEnabled}
                    onChange={(e) => {
                      void setAppPreferences({ notificationsEnabled: e.target.checked }).catch(
                        (err) => showToast(ipcError(err)),
                      );
                    }}
                    className="h-4 w-4 cursor-pointer accent-[var(--accent)]"
                  />
                </div>
              </>
            )}

            {tab === "accounts" && (
              <div className="flex flex-col">
                <div className="mb-2 text-[11.5px] text-[var(--text-muted)]">
                  已接入 {accounts.length} 个邮箱（单账号限流，网易账号自动发送 RFC 2971 ID）
                </div>
                {accounts.map((a) => (
                  <div
                    key={a.id}
                    className="flex items-center justify-between border-b border-[var(--border)] py-2.5"
                  >
                    <div className="flex items-center gap-2">
                      <span
                        className="h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: a.color }}
                      />
                      <div>
                        <div className="text-[12.5px] font-semibold">
                          {a.name}{" "}
                          <span className="font-normal text-[var(--text-muted)]">
                            {a.email}
                          </span>
                        </div>
                        <div className="text-[11px] text-[var(--text-muted)]">
                          {a.group} · {a.protocol}
                          {a.useProxy ? " · 代理" : " · 直连"}
                        </div>
                      </div>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <label className="flex cursor-pointer items-center gap-1 text-[11px] text-[var(--text-secondary)]">
                        <input type="checkbox" aria-label={`${a.name} 走代理`} checked={!!a.useProxy}
                          disabled={proxyBusy || saving}
                          onChange={(e) => void changeProxy(a.id, e.currentTarget.checked)}
                          className="accent-[var(--accent)]" />
                        代理
                      </label>
                      {a.status === "auth_error" && (
                        <button type="button" onClick={() => fixAccountAuth(a.id)} className={accountButton}>重新验证</button>
                      )}
                      <button type="button" onClick={() => editAccount(a.id)} className={accountButton}>编辑</button>
                      <button
                        type="button"
                        onClick={() => removeAccount(a.id)}
                        className="cursor-pointer rounded border border-red-500/30 bg-[var(--danger-soft)] px-2 py-0.5 text-[11px] text-[var(--danger)]"
                      >
                        移除
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}

            {tab === "rules" && <MailRulesPanel />}

            {tab === "privacy" && (
              <div className="flex flex-col gap-2">
                <div className="flex items-center justify-between border-b border-[var(--border)] py-2.5">
                  <div>
                    <div className="font-semibold">本地邮件数据库（SQLite）</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      离线邮件和 FTS5 索引保存在设备上
                    </div>
                  </div>
                  <span className="rounded bg-[var(--success-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--success)]">
                    本地缓存
                  </span>
                </div>
                <div className="flex items-center justify-between border-b border-[var(--border)] py-2.5">
                  <div>
                    <div className="font-semibold">系统凭据库（Keyring）</div>
                    <div className="text-[11.5px] text-[var(--text-muted)]">
                      授权码与 OAuth2 Token 托管于系统凭据管理器
                    </div>
                  </div>
                  <span className="rounded bg-[var(--success-soft)] px-2 py-0.5 text-[11px] font-semibold text-[var(--success)]">
                    安全
                  </span>
                </div>
                <div className="pt-2">
                  <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                    海外邮箱代理地址（HTTP / SOCKS5）
                  </label>
                  <input
                    value={proxyText}
                    readOnly={saving}
                    onChange={(e) => { proxyTouched.current = true; setProxyText(e.currentTarget.value); }}
                    onBlur={() => { void commitProxy().catch((error) => showToast(ipcError(error))); }}
                    placeholder="http://127.0.0.1:7890"
                    className="w-full rounded-lg border border-[var(--border)] bg-[var(--bg-panel)] px-2.5 py-2 text-[12.5px] outline-none focus:border-[var(--accent)]"
                  />
                  <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                    国内 QQ / 163 / 139 默认直连，仅标记「走代理」的海外邮箱使用此代理。
                  </p>
                </div>
              </div>
            )}

            {tab === "ai" && (
              <div className="flex flex-col gap-3">
                <div>
                  <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                    AI 模型服务商（BYOK 本地直连）
                  </label>
                  <select
                    value={desktop ? ai.provider : (Object.keys(AI_PRESETS) as AiProvider[]).find(
                      (provider) => AI_PRESETS[provider].label === aiProvider,
                    ) ?? "deepseek"}
                    disabled={saving || (desktop && aiStatus !== "ready")}
                    onChange={(e) => {
                      const provider = e.target.value as AiProvider;
                      if (!desktop) { setAiProvider(AI_PRESETS[provider].label); return; }
                      setAi(aiDefaults(provider));
                      setApiKey("");
                      setClearApiKey(false);
                      setAiDirty(true);
                    }}
                    className={textField}
                  >
                    {(Object.keys(AI_PRESETS) as AiProvider[]).map((provider) => (
                      <option key={provider} value={provider}>{AI_PRESETS[provider].label}</option>
                    ))}
                  </select>
                </div>
                {desktop && aiStatus !== "ready" && (
                  <p className="text-[11.5px] text-[var(--text-muted)]">
                    {aiStatus === "error" ? "无法读取 AI 设置，请检查系统凭据库并重新打开设置。" : "正在读取 AI 设置…"}
                  </p>
                )}
                {desktop && aiStatus === "ready" && (
                  <>
                    <label className="block text-[12px] font-semibold text-[var(--text-secondary)]">
                      模型端点
                      <input value={ai.baseUrl} readOnly={saving} className={textField}
                        spellCheck={false} placeholder={AI_PRESETS[ai.provider].baseUrl}
                        onChange={(e) => { setAi({ ...ai, baseUrl: e.target.value }); setAiDirty(true); }} />
                    </label>
                    <label className="block text-[12px] font-semibold text-[var(--text-secondary)]">
                      模型名称
                      <input value={ai.model} readOnly={saving} className={textField}
                        spellCheck={false} placeholder={AI_PRESETS[ai.provider].model}
                        onChange={(e) => { setAi({ ...ai, model: e.target.value }); setAiDirty(true); }} />
                    </label>
                    <label className="flex cursor-pointer items-center gap-2 text-[12px] text-[var(--text-secondary)]">
                      <input type="checkbox" checked={ai.useProxy} disabled={saving} className="accent-[var(--accent)]"
                        onChange={(e) => { setAi({ ...ai, useProxy: e.target.checked }); setAiDirty(true); }} />
                      AI 使用全局代理
                    </label>
                  </>
                )}
                <div>
                  <label className="mb-1 block text-[12px] font-semibold text-[var(--text-secondary)]">
                    API Key（仅加密保存于本地 Keyring）
                  </label>
                  <input
                    type="password"
                    autoComplete="off"
                    readOnly={saving || (desktop && aiStatus !== "ready")}
                    value={apiKey}
                    placeholder={ai.hasApiKey ? "已保存，留空保留同端点的 Key" : ai.provider === "ollama" ? "Ollama 可留空" : "输入模型服务的 API Key"}
                    onChange={(e) => {
                      setApiKey(e.target.value);
                      setClearApiKey(false);
                      if (desktop) setAiDirty(true);
                    }}
                    className={textField}
                  />
                  {desktop && ai.hasApiKey && (
                    <label className="mt-1 flex items-center gap-2 text-[11.5px] text-[var(--text-muted)]">
                      <input type="checkbox" checked={clearApiKey} disabled={saving} className="accent-[var(--accent)]"
                        onChange={(e) => { setClearApiKey(e.target.checked); setApiKey(""); setAiDirty(true); }} />
                      清除已保存的 Key
                    </label>
                  )}
                </div>
                <p className="text-[11.5px] text-[var(--text-muted)]">
                  点击摘要、翻译、拟回复或润色时，相关文本会发送到你配置的模型端点。
                </p>
              </div>
            )}
          </div>
        </div>

        <div className="flex justify-end border-t border-[var(--border)] bg-[var(--bg-subtle)] px-4.5 py-3">
          <button
            type="button"
            disabled={saving}
            onClick={() => void finish()}
            className="cursor-pointer rounded-md bg-[var(--accent)] px-4 py-1.5 text-[12px] font-medium text-white hover:brightness-95"
          >
            完成
          </button>
        </div>
      </div>
    </div>
  );
}
