import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Copy, Cpu, Download, ShieldCheck, Wifi } from "lucide-react";
import type { AppSnapshot, Lx04UsbProbeReport } from "./types";
import { Lx04SetupPanel } from "./Lx04SetupPanel";

interface Props {
  snap: AppSnapshot;
  onSnapshot: (snap: AppSnapshot) => void;
  showToast: (msg: string) => void;
}

export function Lx04Toolbox({ snap, onSnapshot, showToast }: Props) {
  // Only for the toolchain pills; the setup card does its own checking.
  const [probe, setProbe] = useState<Lx04UsbProbeReport | null>(null);
  useEffect(() => {
    invoke<Lx04UsbProbeReport>("probe_lx04_usb").then(setProbe).catch(() => {});
  }, []);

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
      {/* 1. USB setup: same card as 上手与连接, plus the device list and rarer actions */}
      <section className="card">
        <div className="card-head">
          <div>
            <span className="step-kicker">USB SETUP · 装机、更新与诊断</span>
            <h3>用 USB 线装机或更新伴侣</h3>
            <p className="muted">
              插上能传数据的线，这里会自动识别音箱并给出下一步：装机、更新、或者提醒你在音箱上点「允许」。安装包里自带
              adb、伴侣{probe?.bundled_apk_version ? ` v${probe.bundled_apk_version}` : ""} 和 AirPlay 组件，不用装命令行工具。
            </p>
          </div>
        </div>
        <div className="status-pill-row">
          <span className={`pill ${probe?.adb_found ? "pill-ok" : "pill-warn"}`}>
            <Cpu size={12} />
            adb：{probe?.adb_found ? "已内置" : "未找到"}
          </span>
          <span className={`pill ${probe?.bundled_apk_found ? "pill-ok" : "pill-warn"}`}>
            <Download size={12} />
            伴侣：
            {probe?.bundled_apk_found
              ? `v${probe.bundled_apk_version ?? "?"} · ${((probe.bundled_apk_size ?? 0) / 1048576).toFixed(1)} MB`
              : "未编译"}
          </span>
          <span className="pill">
            <ShieldCheck size={12} />
            可随时卸载还原 · 保留小爱同学
          </span>
        </div>
        <Lx04SetupPanel snap={snap} onSnapshot={onSnapshot} showToast={showToast} advanced />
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
            <strong>显示「原厂系统 · 未开 USB 调试」：</strong>
            这台音箱还没刷过机。原厂系统打不开 USB 调试，要先刷入官改系统，刷好后插回来就能一键装机。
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
