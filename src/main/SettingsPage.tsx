import { Download, Eraser, FolderOpen, Monitor, Moon, Power, RotateCw, Sun, TriangleAlert, X } from "lucide-react";
import { MouseEvent, ReactNode, useEffect, useState } from "react";
import { ChipList } from "../components/ChipList";
import { ConfirmButton } from "../components/ConfirmButton";
import { CopyButton } from "../components/CopyButton";
import { Segmented } from "../components/Segmented";
import { ShortcutRecorder } from "../components/ShortcutRecorder";
import { Switch } from "../components/Switch";
import { useToast } from "../components/Toast";
import { AppInfo, Settings, Theme, accelText, api, applyTheme, errMsg, useIndexStatus, useModelStatus, useUpdate } from "../lib/api";
import { reducedMotion } from "../lib/motion";

const SHORTCUT_DESC: Record<string, string> = {
  launcher: "搜索文件、剪贴板、片段和命令",
  clipboard: "直接打开启动器的剪贴板模式",
  snippets: "直接打开启动器的文本片段模式",
  files: "直接打开启动器的文件搜索模式",
  main: "显示或隐藏主窗口",
  ocr: "冻结屏幕，框选文字后识别并翻译",
  shot: "冻结屏幕，框选或单击窗口后复制、保存或钉图",
  widget: "显示或隐藏桌面上的便签、待办和专注计时",
};

function Row({ title, desc, children }: { title: string; desc?: ReactNode; children: ReactNode }) {
  return (
    <div className="set-row">
      <div className="set-text"><div className="set-title">{title}</div>{desc && <div className="set-desc">{desc}</div>}</div>
      <div className="set-ctl">{children}</div>
    </div>
  );
}

/** New theme spreads out as a circle from the click point. */
function revealTheme(e: MouseEvent, apply: () => void) {
  const doc = document as Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void> } };
  if (!doc.startViewTransition || reducedMotion()) return apply();
  const x = e.clientX, y = e.clientY;
  doc.startViewTransition(apply).ready.then(() => {
    const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    document.documentElement.animate(
      { clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
      { duration: 650, easing: "cubic-bezier(.3, .7, .1, 1)", pseudoElement: "::view-transition-new(root)" },
    );
  });
}

export function SettingsPage({ settings, update }: { settings: Settings; update: (p: Partial<Settings>) => Promise<Settings> }) {
  const toast = useToast();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const index = useIndexStatus();
  const [drives, setDrives] = useState<string[]>([]);
  const [ocrLangs, setOcrLangs] = useState<string[]>([]);
  const model = useModelStatus();
  const [wantPaddle, setWantPaddle] = useState(false);
  const [shotDir, setShotDir] = useState("");
  useEffect(() => { api.shotDir().then(setShotDir); }, [settings.screenshotDir]);
  // Picking PaddleOCR before its models exist downloads them first, then switches.
  useEffect(() => {
    if (wantPaddle && model?.state === "ready") { setWantPaddle(false); save({ ocrEngine: "paddle" }, "已切换到 PaddleOCR"); }
    if (wantPaddle && model?.state === "missing" && model.error) setWantPaddle(false);
  }, [model?.state]); // eslint-disable-line react-hooks/exhaustive-deps
  const startDownload = () => api.ocrModelDownload().catch((e) => { if (errMsg(e) !== "已取消下载") toast(errMsg(e), { tone: "error" }); });
  const mb = (n: number) => `${(n / 1048576).toFixed(1)} MB`;
  useEffect(() => { api.ocrLanguages().then(setOcrLangs); }, []);
  useEffect(() => { api.fixedDrives().then(setDrives); }, []);
  useEffect(() => { api.getAppInfo().then(setInfo); }, [settings.shortcuts]);

  const upd = useUpdate();
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [backups, setBackups] = useState("");
  useEffect(() => { api.backupsDir().then(setBackups); }, []);
  const checkNow = async () => {
    setChecking(true);
    try { const i = await api.updateCheck(); upd.setInfo(i); setChecked(true); }
    catch (e) { toast(errMsg(e), { tone: "error" }); }
    finally { setChecking(false); }
  };
  const install = async () => {
    setUpdating(true); upd.setProgress(null);
    try { await api.updateInstall(); }
    catch (e) { toast(errMsg(e), { tone: "error" }); setUpdating(false); }
  };

  const save = async (patch: Partial<Settings>, okMsg?: string) => {
    try {
      await update(patch);
      if (okMsg) toast(okMsg);
      return true;
    } catch (e) {
      toast(errMsg(e), { tone: "error" });
      return false;
    }
  };

  return (
    <div className="settings">
      <section className="set-card spot">
        <h5>外观</h5>
        <Row title="主题" desc="自动：跟随 Windows 的深浅色设置">
          <Segmented<Theme> value={settings.theme}
            options={[{ value: "light", label: "浅色", icon: <Sun /> }, { value: "dark", label: "深色", icon: <Moon /> }, { value: "auto", label: "自动", icon: <Monitor /> }]}
            onChange={(v, _d, e) => revealTheme(e, () => { applyTheme(v); save({ theme: v }); })} />
        </Row>
      </section>

      <section className="set-card spot">
        <h5>快捷键</h5>
        <p className="set-note">在任何程序里都能用。点击后按下新的组合键，Esc 取消；再按一次同一个快捷键会关闭。避免用含 Shift+空格 的组合，中文输入法会把它当作全角/半角切换拦截掉。</p>
        {(info?.shortcutActions ?? []).map(([action, label]) => {
          const err = info?.shortcutErrors[action];
          const value = settings.shortcuts[action] ?? "";
          return (
            <div key={action} className="sc-row">
              <Row title={label} desc={SHORTCUT_DESC[action]}>
                <ShortcutRecorder value={value}
                  onCommit={(accel) => save({ shortcuts: { ...settings.shortcuts, [action]: accel } }, `「${label}」已改为 ${accelText(accel)}`)} />
                {action !== "launcher" && (
                  <button className="btn ghost icon" title="清除" disabled={!value}
                    onClick={() => save({ shortcuts: { ...settings.shortcuts, [action]: "" } }, `已清除「${label}」的快捷键`)}><X /></button>
                )}
              </Row>
              {err && <div className="set-warn"><TriangleAlert />{err}，请换一个组合。</div>}
            </div>
          );
        })}
      </section>

      <section className="set-card spot">
        <h5>剪贴板</h5>
        <Row title="记录剪贴板" desc="关闭后新的复制不会保存，已有记录保留">
          <Switch checked={!settings.clipboardPaused} label="记录剪贴板" onChange={(v) => save({ clipboardPaused: !v })} />
        </Row>
        <Row title="最多保留" desc="超出后从最旧的开始删除，置顶的不受影响">
          <Segmented value={String(settings.clipboardMaxItems)} options={[200, 1000, 5000].map((n) => ({ value: String(n), label: `${n} 条` }))}
            onChange={(v) => save({ clipboardMaxItems: Number(v) })} />
        </Row>
        <Row title="保留时长" desc="超过时长的未置顶记录会被自动删除">
          <Segmented value={String(settings.clipboardMaxDays)} options={[["7", "7 天"], ["30", "30 天"], ["0", "永久"]].map(([value, label]) => ({ value, label }))}
            onChange={(v) => save({ clipboardMaxDays: Number(v) })} />
        </Row>
        <Row title="忽略的程序" desc="这些程序在前台时复制的内容不会记录，适合密码管理器">
          <ChipList items={settings.clipboardIgnoreApps} placeholder="+ 程序名" normalize={(s) => s.trim().replace(/\.exe$/i, "")}
            onChange={(apps) => save({ clipboardIgnoreApps: apps })} />
        </Row>
        <Row title="清空历史" desc="删除所有未置顶的记录，无法恢复">
          <ConfirmButton confirmText="再点一次确认清空"
            onConfirm={() => api.clipsClear(true).then((n) => toast(`已清空 ${n} 条记录`, { icon: Eraser })).catch((e) => toast(errMsg(e), { tone: "error" }))}>
            <Eraser />清空
          </ConfirmButton>
        </Row>
      </section>

      <section className="set-card spot">
        <h5>截图翻译</h5>
        <Row title="识别引擎" desc="Windows OCR 系统自带、速度快；PaddleOCR 中文更准，需要先下载模型。两者都在本机离线识别。">
          <Segmented value={wantPaddle ? "paddle" : settings.ocrEngine}
            options={[{ value: "windows", label: "Windows OCR" }, { value: "paddle", label: "PaddleOCR" }]}
            onChange={(v) => {
              if (v === "windows") { setWantPaddle(false); save({ ocrEngine: "windows" }, "已切换到 Windows OCR"); }
              else if (model?.state === "ready") save({ ocrEngine: "paddle" }, "已切换到 PaddleOCR");
              else { setWantPaddle(true); if (model?.state !== "downloading") startDownload(); }
            }} />
        </Row>
        <Row title="PaddleOCR 模型"
          desc={!model ? "…"
            : model.state === "ready" ? `已下载 · ${mb(model.total)} · PP-OCRv5，来自 RapidOCR 官方的 ModelScope 仓库`
            : model.state === "downloading" ? `正在下载 ${mb(model.received)} / ${mb(model.total)}`
            : model.error ? `下载失败：${model.error}`
            : `未下载 · 约 ${mb(model.total)} · 下载后会校验文件完整性`}>
          {model?.state === "downloading" ? (
            <div className="engine-status">
              <div className="dl-bar"><span style={{ width: `${Math.round((model.received / Math.max(1, model.total)) * 100)}%` }} /></div>
              <button className="btn ghost" onClick={() => { setWantPaddle(false); api.ocrModelCancel(); }}>取消</button>
            </div>
          ) : model?.state === "ready" ? (
            <ConfirmButton className="btn ghost danger" confirmText="确认删除模型？"
              onConfirm={async () => {
                if (settings.ocrEngine === "paddle") await save({ ocrEngine: "windows" });
                api.ocrModelRemove().then(() => toast("已删除 PaddleOCR 模型，已切回 Windows OCR")).catch((e) => toast(errMsg(e), { tone: "error" }));
              }}><X />删除</ConfirmButton>
          ) : (
            <button className="btn" onClick={startDownload}><Download />{model?.error ? "重试" : "下载"}</button>
          )}
        </Row>
        <Row title="识别语言" desc={ocrLangs.length ? `已安装的 OCR 语言包：${ocrLangs.join("、")}。识别在本机完成，不联网。` : "正在读取…"}>
          {ocrLangs.length > 0 && !ocrLangs.some((l) => l.startsWith("en")) && (
            <CopyButton label="复制英文包安装命令" doneLabel="已复制，用管理员 PowerShell 运行"
              onCopy={() => api.copyText('Add-WindowsCapability -Online -Name "Language.OCR~~~en-US~0.0.1.0"')} />
          )}
        </Row>
        <Row title="翻译服务" desc="优先用 Google 翻译，失败时自动改用 MyMemory。需要联网，识别出的文字会发送给翻译服务；会使用系统代理。">
          <span className="muted">中文 → 英文，其他 → 中文</span>
        </Row>
      </section>

      <section className="set-card spot">
        <h5>截图</h5>
        <Row title="保存位置" desc="「保存」时图片存到这里；留空表示 图片\Pocket">
          <div className="engine-status">
            <label className="field" style={{ width: 280 }}>
              <input defaultValue={settings.screenshotDir} placeholder={shotDir} spellCheck={false} key={settings.screenshotDir}
                onBlur={(e) => { const v = e.target.value.trim(); if (v !== settings.screenshotDir) save({ screenshotDir: v }, "已更新保存位置"); }}
                onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
            </label>
            <button className="btn" onClick={() => api.shotOpenDir().catch((e) => toast(errMsg(e), { tone: "error" }))}><FolderOpen />打开</button>
          </div>
        </Row>
      </section>

      <section className="set-card spot">
        <h5>文件搜索</h5>
        <Row title="索引位置" desc={settings.searchRoots.length ? "只索引这些文件夹" : `留空表示所有本地磁盘：${drives.join("  ")}`}>
          <ChipList items={settings.searchRoots} placeholder="+ 文件夹路径" mono
            normalize={(s) => { const t = s.trim().replace(/\//g, "\\"); return /^[a-z]:$/i.test(t) ? `${t}\\` : t.replace(/(.)\\+$/, "$1"); }}
            onChange={(v) => save({ searchRoots: v }, "索引范围已更新，正在重建")} />
        </Row>
        <Row title="排除" desc="文件夹名（任何位置都排除）或完整路径">
          <ChipList items={settings.searchExcludes} placeholder="+ 名称或路径" mono onChange={(v) => save({ searchExcludes: v }, "排除项已更新，正在重建")} />
        </Row>
        <Row title="索引状态" desc={index ? (index.state === "scanning" ? `正在扫描，已发现 ${index.scanned.toLocaleString()} 项` : `${index.count.toLocaleString()} 项${index.builtAt ? ` · 更新于 ${new Date(index.builtAt).toLocaleString("zh-CN")}` : ""}`) : "…"}>
          <button className="btn" disabled={index?.state === "scanning"} onClick={() => api.indexRebuild()}><RotateCw />重建索引</button>
        </Row>
      </section>

      <section className="set-card spot">
        <h5>悬浮便签</h5>
        <Row title="保持在最前" desc="悬浮窗显示在其他窗口上方；关闭后会被普通窗口挡住">
          <Switch checked={settings.widgetOnTop} label="保持在最前" onChange={(v) => save({ widgetOnTop: v })} />
        </Row>
        <Row title="不透明度" desc="降低后能透出桌面背景">
          <div className="engine-status">
            <input type="range" className="range" min={40} max={100} step={5} defaultValue={settings.widgetOpacity}
              onChange={(e) => save({ widgetOpacity: Number(e.target.value) })} />
            <span className="muted" style={{ width: 40, textAlign: "right" }}>{settings.widgetOpacity}%</span>
          </div>
        </Row>
        <Row title="专注计时" desc={`专注 ${settings.focusMinutes} 分钟，休息 ${settings.breakMinutes} 分钟，每 ${settings.longBreakEvery} 个专注长休息 ${settings.longBreakMinutes} 分钟。在「便签与待办」页右侧调整。`}>
          <span />
        </Row>
      </section>

      <section className="set-card spot">
        <h5>系统</h5>
        <Row title="开机自动启动" desc="启动后只在托盘里运行，不弹出窗口">
          <Switch checked={settings.autostart} label="开机自动启动" onChange={(v) => save({ autostart: v }, v ? "已开启开机自启" : "已关闭开机自启")} />
        </Row>
        <Row title="关闭主窗口时隐藏到托盘" desc="关闭后 Pocket 仍在后台运行，全局快捷键照常可用">
          <Switch checked={settings.closeToTray} label="关闭主窗口时隐藏到托盘" onChange={(v) => save({ closeToTray: v })} />
        </Row>
      </section>

      <section className="set-card spot">
        <h5>数据</h5>
        <Row title="数据位置" desc={<span className="mono path">{info?.dataDir ?? "…"}</span>}>
          <button className="btn" onClick={() => api.openDataDir().catch((e) => toast(errMsg(e), { tone: "error" }))}><FolderOpen />打开文件夹</button>
        </Row>
      </section>

      <section className="set-card spot">
        <h5>关于与更新</h5>
        <Row title="Pocket" desc={`版本 ${info?.version ?? "…"} · 流光`}>
          <button className="btn ghost danger" onClick={() => api.quit()}><Power />退出 Pocket</button>
        </Row>
        <Row title={upd.info ? `新版本 ${upd.info.version}` : "检查更新"}
          desc={updating && upd.progress ? (
              upd.progress.phase === "download" ? `正在下载 ${mb(upd.progress.done)}${upd.progress.total ? ` / ${mb(upd.progress.total)}` : ""}`
              : upd.progress.phase === "backup" ? "正在备份数据…" : "正在安装，Pocket 会自动重启…")
            : upd.info ? (upd.info.notes || "安装前会自动备份数据，安装后自动重启")
            : checked ? "已经是最新版本" : "从 GitHub 下载，安装包经过签名校验"}>
          {updating ? (
            <div className="dl-bar"><span style={{ width: `${upd.progress?.phase === "download" && upd.progress.total ? Math.round((upd.progress.done / upd.progress.total) * 100) : upd.progress && upd.progress.phase !== "download" ? 100 : 0}%` }} /></div>
          ) : upd.info ? (
            <button className="btn primary" onClick={install}><Download />下载并安装</button>
          ) : (
            <button className="btn" disabled={checking} onClick={checkNow}><RotateCw className={checking ? "spin" : undefined} />{checking ? "正在检查…" : "检查更新"}</button>
          )}
        </Row>
        <Row title="自动检查更新" desc="启动后和之后每 6 小时检查一次，有新版本时提示，不会自动安装">
          <Switch checked={settings.updateCheck} label="自动检查更新" onChange={(v) => save({ updateCheck: v })} />
        </Row>
        <Row title="更新前的数据备份" desc={<>每次更新前备份一次，保留最近 5 份：<span className="mono path">{backups}</span></>}>
          <button className="btn" onClick={() => api.openFile(backups).catch((e) => toast(errMsg(e), { tone: "error" }))}><FolderOpen />打开</button>
        </Row>
      </section>
    </div>
  );
}
