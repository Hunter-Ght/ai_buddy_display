import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AlertTriangle, CheckCircle2, Download, Info, Play, RefreshCw, Trash2, Usb } from "lucide-react";
import type { AdbDeviceInfo, AppSnapshot, Lx04SetupProgress, Lx04UsbProbeReport } from "./types";

/**
 * Getting a speaker ready over USB: one card that always says what the next step is, shared by
 * 「上手与连接」 (compact) and 「音箱工具箱」 (with the device list and the rarer actions).
 *
 * It re-checks USB on its own every few seconds, so plugging in, tapping 允许 on the speaker or
 * finishing a flash moves it along without pressing anything.
 */
interface Props {
  snap: AppSnapshot;
  onSnapshot: (snap: AppSnapshot) => void;
  showToast: (msg: string) => void;
  /** Toolbox: device list, wake / uninstall / clear-gift buttons. */
  advanced?: boolean;
}

const POLL_MS = 4000;

/** "2.12.0" < "2.13" etc.; unknown versions never count as older. */
export function isOlderVersion(installed: string | null | undefined, bundled: string | null | undefined): boolean {
  if (!installed || !bundled) return false;
  const a = installed.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  const b = bundled.replace(/^v/i, "").split(".").map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const x = a[i] ?? 0;
    const y = b[i] ?? 0;
    if (x !== y) return x < y;
  }
  return false;
}

type Stage =
  | { kind: "checking" }
  | { kind: "no_adb" }
  | { kind: "stock"; serial: string }
  | { kind: "unauthorized"; dev: AdbDeviceInfo }
  | { kind: "install"; dev: AdbDeviceInfo }
  | { kind: "update"; dev: AdbDeviceInfo }
  | { kind: "installed"; dev: AdbDeviceInfo }
  | { kind: "linked" }
  | { kind: "nothing" };

export function Lx04SetupPanel({ snap, onSnapshot, showToast, advanced = false }: Props) {
  const [probe, setProbe] = useState<Lx04UsbProbeReport | null>(null);
  const [probing, setProbing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selectedSerial, setSelectedSerial] = useState("");
  const [progress, setProgress] = useState<Lx04SetupProgress | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const busyRef = useRef(false);
  busyRef.current = busy;

  const refresh = async (quiet = false) => {
    if (busyRef.current) return;
    if (!quiet) setProbing(true);
    try {
      const rep = await invoke<Lx04UsbProbeReport>("probe_lx04_usb");
      setProbe(rep);
    } catch (e) {
      if (!quiet) showToast(`USB 检测失败：${String(e)}`);
    } finally {
      if (!quiet) setProbing(false);
    }
  };

  useEffect(() => {
    refresh(true);
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") refresh(true);
    }, POLL_MS);
    const unlisten = listen<Lx04SetupProgress>("lx04-setup-progress", (ev) => {
      setProgress(ev.payload);
      setLogs((prev) => [...prev.slice(-14), `[${ev.payload.percent}%] ${ev.payload.message}`]);
    });
    return () => {
      window.clearInterval(timer);
      unlisten.then((fn) => fn());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const devices = probe?.devices ?? [];
  const ready =
    devices.find((d) => d.serial === selectedSerial && d.auth_state === "ready") ??
    devices.find((d) => d.auth_state === "ready");
  const unauthorized = devices.find((d) => d.auth_state === "unauthorized");
  const bundled = probe?.bundled_apk_version ?? null;
  const linked = snap.device.status === "connected";

  const stage: Stage = !probe
    ? { kind: "checking" }
    : !probe.adb_found
      ? { kind: "no_adb" }
      : ready && !ready.app_installed
        ? { kind: "install", dev: ready }
        : ready && isOlderVersion(ready.app_version, bundled)
          ? { kind: "update", dev: ready }
          : ready && !linked
            ? { kind: "installed", dev: ready }
            : linked
              ? { kind: "linked" }
              : unauthorized
                ? { kind: "unauthorized", dev: unauthorized }
                : probe.stock_usb_devices.length > 0
                  ? { kind: "stock", serial: probe.stock_usb_devices[0] }
                  : { kind: "nothing" };

  const provision = async (dev?: AdbDeviceInfo) => {
    setBusy(true);
    busyRef.current = true;
    setLogs([]);
    setProgress({ stage: "start", percent: 5, message: "准备开始…" });
    try {
      const res = await invoke<{ serial: string; probe: Lx04UsbProbeReport; snapshot: AppSnapshot }>(
        "provision_lx04_usb",
        { serial: dev?.serial ?? null },
      );
      setProbe(res.probe);
      onSnapshot(res.snapshot);
      showToast("装好了！音箱正在连上这台 Mac");
    } catch (e) {
      showToast(`没装完：${String(e)}`);
      setLogs((prev) => [...prev, `❌ ${String(e)}`]);
    } finally {
      setBusy(false);
      busyRef.current = false;
    }
  };

  const wake = async () => {
    setBusy(true);
    try {
      await invoke<string>("launch_lx04_app", { serial: ready?.serial ?? null });
      showToast("已打通 USB 线路并打开音箱上的伴侣");
    } catch (e) {
      showToast(`打开失败：${String(e)}`);
    } finally {
      setBusy(false);
      refresh(true);
    }
  };

  const uninstall = async () => {
    setBusy(true);
    try {
      showToast(await invoke<string>("uninstall_lx04_usb", { serial: ready?.serial ?? null }));
    } catch (e) {
      showToast(`卸载失败：${String(e)}`);
    } finally {
      setBusy(false);
      refresh(true);
    }
  };

  const clearGift = async () => {
    setBusy(true);
    try {
      onSnapshot(await invoke<AppSnapshot>("clear_gift_card_on_lx04"));
      showToast("已解除音箱的开箱贺卡封存，恢复实时看板");
    } catch (e) {
      showToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const devName = (d: AdbDeviceInfo) => d.model ?? d.serial;
  const transport =
    snap.device.transport === "usb" ? "USB 线" : snap.device.transport === "ble" ? "蓝牙" : "Wi-Fi";

  let tone = "callout-info";
  let icon = <Info size={16} />;
  let body: React.ReactNode = null;
  let action: React.ReactNode = null;
  switch (stage.kind) {
    case "checking":
      body = "正在检测 USB…";
      break;
    case "no_adb":
      tone = "callout-warn";
      icon = <AlertTriangle size={16} />;
      body = "这个安装包里没有找到 adb 工具，没法通过 USB 装机。请重新下载完整的安装包。";
      break;
    case "stock":
      tone = "callout-warn";
      icon = <AlertTriangle size={16} />;
      body = (
        <>
          <strong>检测到一台小爱音箱，但它还是原厂系统。</strong>
          原厂系统打不开 USB 调试，需要先刷入官改系统（刷机包不随本软件提供）。刷好、开启 USB 调试后插回来，这里会自动进入下一步。
        </>
      );
      break;
    case "unauthorized":
      tone = "callout-warn";
      icon = <AlertTriangle size={16} />;
      body = (
        <>
          <strong>看一眼音箱屏幕：</strong>勾选「一律允许使用这台计算机进行调试」，再点「确定」。点完这里会自动继续。
        </>
      );
      break;
    case "install":
      tone = "callout-ok";
      icon = <Usb size={16} />;
      body = (
        <>
          <strong>已连上 {devName(stage.dev)}，还没装伴侣。</strong>
          点一下自动安装伴侣{bundled ? ` v${bundled}` : ""}和 AirPlay 组件、打开充电常亮，并点亮屏幕，大约半分钟。
        </>
      );
      action = (
        <button className="btn btn-primary" onClick={() => provision(stage.dev)} disabled={busy}>
          <Download size={13} />
          一键装机并点亮
        </button>
      );
      break;
    case "update":
      tone = "callout-ok";
      icon = <Download size={16} />;
      body = (
        <>
          <strong>有新版伴侣：</strong>音箱上是 v{stage.dev.app_version}，这台 Mac 带的是 v{bundled}。更新不会清掉音箱上的设置。
        </>
      );
      action = (
        <button className="btn btn-primary" onClick={() => provision(stage.dev)} disabled={busy}>
          <Download size={13} />
          一键更新
        </button>
      );
      break;
    case "installed":
      body = (
        <>
          <strong>{devName(stage.dev)} 已装好伴侣 v{stage.dev.app_version}</strong>，但还没连上这台 Mac。点一下打开音箱上的伴侣并走 USB 线连上。
        </>
      );
      action = (
        <button className="btn btn-primary" onClick={wake} disabled={busy}>
          <Play size={13} />
          打开并连接
        </button>
      );
      break;
    case "linked":
      tone = "callout-ok";
      icon = <CheckCircle2 size={16} />;
      body = (
        <>
          <strong>已连上！</strong>
          {snap.device.device_name ?? "小爱触屏音箱 LX04"} · {transport}
          {snap.device.app_version ? ` · 伴侣 v${snap.device.app_version}` : ""}
        </>
      );
      break;
    case "nothing":
      body = (
        <>
          <strong>第一次用？</strong>用一根<strong>能传数据</strong>的线把音箱接到这台 Mac（原装白线只能充电），这里会自动识别并给出下一步。
          <br />
          <strong>别人已经帮你装好了？</strong>让音箱和这台 Mac 连同一个 Wi-Fi，2 秒内会自动连上，不用插线。
        </>
      );
      break;
  }

  return (
    <div className="setup-panel">
      <div className={`callout ${tone}`} style={{ justifyContent: "space-between", alignItems: "center", gap: 12 }}>
        <span style={{ display: "flex", gap: 8, alignItems: "flex-start" }}>
          <span style={{ flexShrink: 0, marginTop: 1 }}>{icon}</span>
          <span>{body}</span>
        </span>
        <span style={{ display: "flex", gap: 6, flexShrink: 0 }}>
          {action}
          <button className="btn btn-ghost" onClick={() => refresh(false)} disabled={probing || busy} title="重新检测 USB">
            <RefreshCw size={12} className={probing ? "spin" : ""} />
          </button>
        </span>
      </div>

      {progress && (busy || progress.percent < 100) && (
        <div className="progress-box">
          <div className="progress-head">
            <span>{progress.message}</span>
            <strong>{progress.percent}%</strong>
          </div>
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${progress.percent}%` }} />
          </div>
          {advanced && logs.length > 0 && <pre className="progress-log">{logs.join("\n")}</pre>}
        </div>
      )}

      {advanced && devices.length > 0 && (
        <div className="device-list" style={{ marginTop: 10 }}>
          {devices.map((dev) => (
            <div
              key={dev.serial}
              className={`device-row ${ready?.serial === dev.serial ? "active" : ""}`}
              onClick={() => setSelectedSerial(dev.serial)}
            >
              <div className="device-row-main">
                <div className="device-row-title">
                  <Usb size={15} />
                  <strong>{dev.model ?? "Android 设备"}</strong>
                  <code>{dev.serial}</code>
                  <span
                    className={`mini-badge ${
                      dev.auth_state === "ready" ? "badge-ok" : dev.auth_state === "unauthorized" ? "badge-warn" : "badge-muted"
                    }`}
                  >
                    {dev.auth_state === "ready" ? "已授权" : dev.auth_state === "unauthorized" ? "等你在音箱上点允许" : dev.auth_state}
                  </span>
                </div>
                {dev.auth_state === "ready" && (
                  <div className="device-row-meta">
                    <span>Android {dev.android_version ?? "?"}</span>
                    <span>屏幕 {dev.screen_size ?? "800×480"}</span>
                    <span>Wi-Fi：{dev.wifi_ip ?? "未连（走 USB 也行）"}</span>
                    <span>
                      伴侣：{dev.app_installed ? `v${dev.app_version ?? "?"}` : "未安装"}
                      {dev.app_installed && isOlderVersion(dev.app_version, bundled) ? `（可更新到 v${bundled}）` : ""}
                    </span>
                    <span>USB 线路：{dev.reverse_active ? "已打通" : "未建立"}</span>
                  </div>
                )}
              </div>
            </div>
          ))}
          {probe?.stock_usb_devices.map((serial) => (
            <div key={serial} className="device-row">
              <div className="device-row-main">
                <div className="device-row-title">
                  <Usb size={15} />
                  <strong>LX04</strong>
                  <code>{serial}</code>
                  <span className="mini-badge badge-warn">原厂系统 · 未开 USB 调试</span>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}

      {advanced && (
        <div className="btn-row" style={{ marginTop: 12 }}>
          <button className="btn btn-primary" onClick={() => provision(ready)} disabled={busy || !ready || !probe?.bundled_apk_found}>
            <Download size={15} />
            {ready?.app_installed ? "重新安装 / 更新伴侣" : "一键装机并点亮"}
          </button>
          <button className="btn btn-secondary" onClick={wake} disabled={busy || !ready}>
            <Play size={14} />
            打开并连接
          </button>
          {snap.device.gift_sealed && (
            <button className="btn btn-secondary" onClick={clearGift} disabled={busy}>
              解除封存贺卡
            </button>
          )}
          <button className="btn btn-danger-ghost" onClick={uninstall} disabled={busy || !ready}>
            <Trash2 size={14} />
            卸载并还原
          </button>
        </div>
      )}
    </div>
  );
}
