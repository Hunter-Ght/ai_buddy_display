import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  CheckCircle2,
  Copy,
  Cpu,
  Download,
  Play,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Usb,
  Wifi,
} from "lucide-react";
import type {
  AdbDeviceInfo,
  AppSnapshot,
  Lx04SetupProgress,
  Lx04UsbProbeReport,
} from "./types";

interface Props {
  snap: AppSnapshot;
  onSnapshot: (snap: AppSnapshot) => void;
  showToast: (msg: string) => void;
}

export function Lx04Toolbox({ snap, onSnapshot, showToast }: Props) {
  const [probe, setProbe] = useState<Lx04UsbProbeReport | null>(null);
  const [probing, setProbing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [selectedSerial, setSelectedSerial] = useState<string>("");
  const [progress, setProgress] = useState<Lx04SetupProgress | null>(null);
  const [logs, setLogs] = useState<string[]>([]);

  const refreshProbe = async () => {
    setProbing(true);
    try {
      const rep = await invoke<Lx04UsbProbeReport>("probe_lx04_usb");
      setProbe(rep);
      const ready = rep.devices.find((d) => d.auth_state === "ready");
      if (ready && !selectedSerial) {
        setSelectedSerial(ready.serial);
      } else if (rep.devices.length === 1) {
        setSelectedSerial(rep.devices[0].serial);
      }
    } catch (e) {
      showToast(`USB 探测失败：${String(e)}`);
    } finally {
      setProbing(false);
    }
  };

  useEffect(() => {
    refreshProbe();
    const unlistenPromise = listen<Lx04SetupProgress>("lx04-setup-progress", (ev) => {
      setProgress(ev.payload);
      setLogs((prev) => [...prev.slice(-14), `[${ev.payload.percent}%] ${ev.payload.message}`]);
    });
    return () => {
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  const readyDevice: AdbDeviceInfo | undefined =
    probe?.devices.find((d) => d.serial === selectedSerial && d.auth_state === "ready") ??
    probe?.devices.find((d) => d.auth_state === "ready");

  const unauthorizedDevice = probe?.devices.find((d) => d.auth_state === "unauthorized");

  const handleProvision = async () => {
    setBusy(true);
    setLogs([]);
    setProgress({ stage: "start", percent: 5, message: "准备开始一键装机…" });
    try {
      const res = await invoke<{
        serial: string;
        probe: Lx04UsbProbeReport;
        snapshot: AppSnapshot;
      }>("provision_lx04_usb", {
        serial: readyDevice?.serial ?? null,
      });
      setProbe(res.probe);
      onSnapshot(res.snapshot);
      showToast("装机完成！小爱触屏音箱 LX04 伴侣已安装并启动。");
    } catch (e) {
      showToast(`装机未完成：${String(e)}`);
      setLogs((prev) => [...prev, `❌ 错误：${String(e)}`]);
    } finally {
      setBusy(false);
    }
  };

  const handleWakeLaunch = async () => {
    setBusy(true);
    try {
      await invoke<string>("launch_lx04_app", {
        serial: readyDevice?.serial ?? null,
      });
      showToast("已重新打通 USB 隧道并唤醒小爱伴侣画面");
      await refreshProbe();
    } catch (e) {
      showToast(`拉起失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleUninstall = async () => {
    setBusy(true);
    try {
      const msg = await invoke<string>("uninstall_lx04_usb", {
        serial: readyDevice?.serial ?? null,
      });
      showToast(msg);
      await refreshProbe();
    } catch (e) {
      showToast(`卸载失败：${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleClearGift = async () => {
    setBusy(true);
    try {
      const updated = await invoke<AppSnapshot>("clear_gift_card_on_lx04");
      onSnapshot(updated);
      showToast("已解除音箱的开箱贺卡封存，恢复实时 AI 看板");
    } catch (e) {
      showToast(String(e));
    } finally {
      setBusy(false);
    }
  };

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      showToast(`已复制 ${label}：${text}`);
    } catch {
      showToast(text);
    }
  };

  return (
    <div className="stack-lg">
      {/* 1. USB ADB Provisioning Card */}
      <section className="card">
        <div className="card-head">
          <div>
            <span className="step-kicker">LX04 PROVISIONING · 到手首装 & 升级</span>
            <h3>小爱触屏音箱 LX04 · USB 一键装机与诊断</h3>
            <p className="muted">
              拿到已刷官改开好 USB 调试的 LX04 后，插上数据线点一次「一键装机」，自动安装 60KB
              纯原生伴侣 APK、开启充电常亮、打通公司 USB 专线并点亮屏幕。全程免命令行。
            </p>
          </div>
          <button className="btn btn-ghost" onClick={refreshProbe} disabled={probing || busy}>
            <RefreshCw size={14} className={probing ? "spin" : ""} />
            重新扫描 USB
          </button>
        </div>

        {/* Bundled toolchain badges */}
        <div className="status-pill-row">
          <span className={`pill ${probe?.adb_found ? "pill-ok" : "pill-warn"}`}>
            <Cpu size={12} />
            内置 ADB：{probe?.adb_found ? "就绪（免安装）" : "未找到"}
          </span>
          <span className={`pill ${probe?.bundled_apk_found ? "pill-ok" : "pill-warn"}`}>
            <Download size={12} />
            伴侣 APK：
            {probe?.bundled_apk_found
              ? `已内置 (${Math.max(1, Math.round((probe.bundled_apk_size ?? 0) / 1024))} KB)`
              : "未编译"}
          </span>
          <span className="pill">
            <ShieldCheck size={12} />
            安全可逆 · 保留小爱同学语音
          </span>
        </div>

        {/* Live diagnosis hint */}
        {probe && (
          <div
            className={`callout ${
              readyDevice
                ? "callout-ok"
                : unauthorizedDevice
                  ? "callout-warn"
                  : "callout-info"
            }`}
          >
            {readyDevice ? (
              <CheckCircle2 size={16} />
            ) : (
              <AlertTriangle size={16} />
            )}
            <span>{probe.hint}</span>
          </div>
        )}

        {/* Detected USB Devices Table */}
        {probe && probe.devices.length > 0 && (
          <div className="device-list">
            {probe.devices.map((dev) => (
              <div
                key={dev.serial}
                className={`device-row ${selectedSerial === dev.serial ? "active" : ""}`}
                onClick={() => setSelectedSerial(dev.serial)}
              >
                <div className="device-row-main">
                  <div className="device-row-title">
                    <Usb size={15} />
                    <strong>{dev.model ?? "Android 设备"}</strong>
                    <code>{dev.serial}</code>
                    <span
                      className={`mini-badge ${
                        dev.auth_state === "ready"
                          ? "badge-ok"
                          : dev.auth_state === "unauthorized"
                            ? "badge-warn"
                            : "badge-muted"
                      }`}
                    >
                      {dev.auth_state === "ready"
                        ? "已授权就绪"
                        : dev.auth_state === "unauthorized"
                          ? "请在音箱屏幕上点允许"
                          : dev.auth_state}
                    </span>
                  </div>
                  {dev.auth_state === "ready" && (
                    <div className="device-row-meta">
                      <span>Android {dev.android_version ?? "?"}</span>
                      <span>分辨率 {dev.screen_size ?? "800×480"}</span>
                      <span>Wi-Fi IP: {dev.wifi_ip ?? "未连 Wi-Fi（走 USB 即可）"}</span>
                      <span>
                        伴侣 APK: {dev.app_installed ? `已装 v${dev.app_version ?? "2.0"}` : "未安装"}
                      </span>
                      <span>USB 隧道: {dev.reverse_active ? "已打通" : "待建立"}</span>
                    </div>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Primary Action Buttons */}
        <div className="btn-row" style={{ marginTop: 14 }}>
          <button
            className="btn btn-primary"
            onClick={handleProvision}
            disabled={busy || !readyDevice || !probe?.bundled_apk_found}
          >
            <Download size={15} />
            {readyDevice?.app_installed
              ? "一键更新伴侣 APK 并点亮屏幕"
              : "一键安装伴侣 APK 并点亮屏幕"}
          </button>
          <button
            className="btn btn-secondary"
            onClick={handleWakeLaunch}
            disabled={busy || !readyDevice}
          >
            <Play size={14} />
            唤醒并拉起伴侣界面
          </button>
          {snap.device.gift_sealed && (
            <button className="btn btn-secondary" onClick={handleClearGift} disabled={busy}>
              解除封存贺卡
            </button>
          )}
          <button
            className="btn btn-danger-ghost"
            onClick={handleUninstall}
            disabled={busy || !readyDevice}
          >
            <Trash2 size={14} />
            安全卸载并还原
          </button>
        </div>

        {/* Live Provisioning Progress Bar & Log */}
        {progress && (
          <div className="progress-box">
            <div className="progress-head">
              <span>{progress.message}</span>
              <strong>{progress.percent}%</strong>
            </div>
            <div className="progress-track">
              <div className="progress-fill" style={{ width: `${progress.percent}%` }} />
            </div>
            {logs.length > 0 && (
              <pre className="progress-log">{logs.join("\n")}</pre>
            )}
          </div>
        )}
      </section>

      {/* 2. Home Wi-Fi Zero-Config Discovery & Manual Fallback */}
      <section className="card">
        <div className="card-head">
          <div>
            <span className="step-kicker">HOME WI-FI · 局域网零配置发现</span>
            <h3>本机局域网服务与在线音箱</h3>
            <p className="muted">
              在家里使用时，只要 Mac 与小爱连在同一 Wi-Fi 下，双方会通过 UDP 47892
              自动发现并秒连。如果遇到路由器隔离广播，可在音箱「连接设置」手动输入下方本机 IP。
            </p>
          </div>
        </div>

        <div className="lan-ip-grid">
          {snap.lan_ips.length > 0 ? (
            snap.lan_ips.map((ip) => (
              <div key={ip} className="lan-ip-chip">
                <Wifi size={14} />
                <span>
                  {ip}:{snap.sync_port}
                </span>
                <button
                  className="icon-btn"
                  title="复制地址"
                  onClick={() => copyText(ip, "Mac 局域网 IP")}
                >
                  <Copy size={13} />
                </button>
              </div>
            ))
          ) : (
            <span className="muted">当前未检测到活跃的局域网 IPv4（公司纯 USB 专线不受影响）</span>
          )}
        </div>

        <div style={{ marginTop: 14 }}>
          <div className="sub-label">局域网内发现的小爱 LX04 ({snap.discovered_lan.length})</div>
          {snap.discovered_lan.length === 0 ? (
            <p className="muted" style={{ marginTop: 6 }}>
              暂未收到局域网广播——请确认小爱已连接同一 Wi-Fi 且已打开「小爱 AI 伴侣」App。
            </p>
          ) : (
            <div className="device-list" style={{ marginTop: 8 }}>
              {snap.discovered_lan.map((d) => (
                <div key={d.device_id} className="device-row">
                  <div className="device-row-main">
                    <div className="device-row-title">
                      <Wifi size={14} />
                      <strong>{d.model}</strong>
                      <code>{d.ip}</code>
                      <span className="mini-badge badge-ok">v{d.app_version}</span>
                      {d.gift_sealed && <span className="mini-badge badge-warn">礼物封存中</span>}
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </section>

      {/* 3. Hardware & Cable Pitfall Checklist */}
      <section className="card">
        <div className="card-head">
          <div>
            <span className="step-kicker">TROUBLESHOOTING · 实体机避坑速查</span>
            <h3>常见连接问题 10 秒排查</h3>
          </div>
        </div>
        <ul className="checklist">
          <li>
            <strong>插上线没反应 / 扫描不到设备：</strong>
            LX04 原装白线只有供电脚、没有数据芯！请更换大牌（绿联/Anker/毕亚兹）标明「支持数据传输」的
            Type-C 转 Micro-USB 数据线。
          </li>
          <li>
            <strong>大音量或开机时音箱反复重启：</strong>
            LX04 需要 5V/2A 供电；请直接插 MacBook 原生 Type-C 口或带独立供电的扩展坞，不要插无源
            USB-A 分线器。
          </li>
          <li>
            <strong>提示「unauthorized / 等待授权」：</strong>
            点亮小爱屏幕，勾选弹出框里的「一律允许使用这台计算机进行调试」再点「确定」。
          </li>
          <li>
            <strong>在公司用需要连公司 Wi-Fi 吗？</strong>
            完全不需要！装好一次伴侣 APK 后，公司工位插上数据线，本软件会自动通过{" "}
            <code>adb reverse</code> 专线传图，彻底绕开企业 802.1X Wi-Fi 认证。
          </li>
        </ul>
      </section>
    </div>
  );
}
