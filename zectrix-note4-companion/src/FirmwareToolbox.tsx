import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Check,
  Copy,
  Cpu,
  Download,
  HardDrive,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Terminal,
  Upload,
  Usb,
} from "lucide-react";
import type {
  BackupRecord,
  ChipProbeResult,
  FirmwareProgressEvent,
  FirmwareToolboxStatus,
} from "./types";

interface Props {
  onToast: (msg: string) => void;
}

const formatSize = (bytes: number) => {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} B`;
};

const formatTime = (ts: number) => {
  if (!ts) return "--";
  return new Date(ts * 1000).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
};

export const FirmwareToolbox: React.FC<Props> = ({ onToast }) => {
  const [status, setStatus] = useState<FirmwareToolboxStatus | null>(null);
  const [selectedPort, setSelectedPort] = useState("");
  const [selectedBackupPath, setSelectedBackupPath] = useState("");
  const [customAppBin, setCustomAppBin] = useState("");
  const [customMergedBin, setCustomMergedBin] = useState("");
  const [probe, setProbe] = useState<ChipProbeResult | null>(null);
  const [working, setWorking] = useState<string | null>(null);
  const [progressPct, setProgressPct] = useState<number | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [showPartitions, setShowPartitions] = useState(false);

  const loadStatus = async () => {
    try {
      const s = await invoke<FirmwareToolboxStatus>("firmware_toolbox_status");
      setStatus(s);
      if (!selectedPort && s.usb_ports.length > 0) {
        setSelectedPort(s.usb_ports[0].port);
      }
      if (!selectedBackupPath && s.backups.length > 0) {
        setSelectedBackupPath(s.backups[0].path);
      }
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  useEffect(() => {
    loadStatus();
    let unlisten: (() => void) | null = null;
    listen<FirmwareProgressEvent>("firmware-progress", (ev) => {
      if (ev.payload.percent != null) setProgressPct(ev.payload.percent);
      setLogs((prev) => [...prev.slice(-40), ev.payload.line]);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const selectedBackup: BackupRecord | undefined = status?.backups.find(
    (b) => b.path === selectedBackupPath
  );

  const handleProbe = async () => {
    if (!selectedPort) {
      onToast("请先用支持数据传输的 USB-C 线连接 NOTE4 并刷新端口");
      return;
    }
    setWorking("probe");
    setErrorMsg(null);
    setLogs([`正在只读体检 ${selectedPort} 上的 ESP32-S3 芯片...`]);
    try {
      const res = await invoke<ChipProbeResult>("firmware_probe_chip", { port: selectedPort });
      setProbe(res);
      setLogs((prev) => [
        ...prev,
        `✓ 芯片：${res.chip}`,
        `✓ MAC：${res.mac ?? "未知"}  |  Flash：${res.flash_size ?? "未知"}`,
      ]);
      onToast("芯片只读体检通过！Flash 可正常读取，无写入风险");
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setWorking(null);
    }
  };

  const handleBackup = async () => {
    if (!selectedPort) {
      onToast("请先选择 NOTE4 的 USB-C 串口");
      return;
    }
    setWorking("backup");
    setErrorMsg(null);
    setProgressPct(0);
    setLogs([`开始备份 16 MB 原厂 Flash（约需 35~50 秒，请勿拔线）...`]);
    try {
      const rec = await invoke<BackupRecord>("firmware_backup_factory", { port: selectedPort });
      setSelectedBackupPath(rec.path);
      await loadStatus();
      onToast(`16 MB 原厂固件备份成功！SHA-256 已校验保存`);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setWorking(null);
    }
  };

  const handleFlashDual = async () => {
    if (!selectedPort || !selectedBackup) {
      onToast("请先选择 USB 端口和已校验的 16 MB 原厂备份");
      return;
    }
    setWorking("flash_dual");
    setErrorMsg(null);
    setProgressPct(0);
    setLogs(["正在启动双系统无损写入（仅写空闲副 OTA 槽，原厂系统与 Wi-Fi 保留）..."]);
    try {
      const msg = await invoke<string>("firmware_flash_dual_ota", {
        port: selectedPort,
        backupPath: selectedBackup.path,
        appBinPath: customAppBin.trim() || null,
      });
      setProgressPct(100);
      setLogs((prev) => [...prev, `✅ ${msg}`]);
      onToast(msg);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setWorking(null);
    }
  };

  const handleFlashFull = async () => {
    if (!selectedPort || !selectedBackup) {
      onToast("安全保护：必须先完成并选中一份 16 MB 原厂备份");
      return;
    }
    setWorking("flash_full");
    setErrorMsg(null);
    setProgressPct(0);
    setLogs(["正在写入完整 0x0 合并镜像（随时可用下方 16 MB 备份还原原厂）..."]);
    try {
      const msg = await invoke<string>("firmware_flash_full", {
        port: selectedPort,
        backupPath: selectedBackup.path,
        mergedBinPath: customMergedBin.trim() || null,
      });
      setProgressPct(100);
      setLogs((prev) => [...prev, `✅ ${msg}`]);
      onToast(msg);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setWorking(null);
    }
  };

  const handleRestore = async () => {
    if (!selectedPort || !selectedBackup) {
      onToast("请先选择 USB 端口和要还原的 16 MB 原厂备份");
      return;
    }
    setWorking("restore");
    setErrorMsg(null);
    setProgressPct(0);
    setLogs([`正在校验 SHA-256 并还原原厂备份：${selectedBackup.filename}...`]);
    try {
      const msg = await invoke<string>("firmware_restore_backup", {
        port: selectedPort,
        backupPath: selectedBackup.path,
      });
      setProgressPct(100);
      setLogs((prev) => [...prev, `✅ ${msg}`]);
      onToast(msg);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setWorking(null);
    }
  };

  return (
    <>
      <div className="welcome-banner">
        <div className="welcome-copy">
          <span className="welcome-kicker">NOTE4 DIRECT · FIRMWARE & DUAL-OS TOOLBOX</span>
          <div className="welcome-title">原厂备份 · 双系统刷机 · 防变砖还原中心</div>
          <div className="welcome-sub">
            先备份 16 MB 原厂完整 Flash 并自动解析分区表；若支持双 OTA 槽位，可将蓝牙/USB-C 自研固件无损写入副槽，<strong>开机按住「上+下键」或在本软件内随时切回原厂 3.7.5</strong>。仅限黑白 NOTE4，切勿刷入四色 NOTE4C。
          </div>
        </div>
      </div>

      {/* Step 1: Environment & USB-C Port Probe */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <span className={`step-badge ${probe ? "done" : ""}`}>STEP 1</span>
            USB-C 端口检测与芯片只读体检
          </div>
          <button className="btn" onClick={loadStatus} disabled={Boolean(working)}>
            <RefreshCw size={12} />
            刷新端口
          </button>
        </div>

        <div className="status-list" style={{ marginBottom: 10 }}>
          <div className="status-item">
            <div className="status-meta">
              <span className="status-name">esptool 烧录引擎</span>
              <span className="status-reason">
                {status?.esptool_found
                  ? `已就绪 · ${status.esptool_version} (${status.esptool_cmd})`
                  : "未检测到 esptool（用于无损备份 16 MB Flash 与烧录）"}
              </span>
            </div>
            {status?.esptool_found ? (
              <span className="badge badge-ok">✓ 已就绪</span>
            ) : (
              <button
                className="btn"
                onClick={() => {
                  navigator.clipboard?.writeText("pip3 install esptool");
                  onToast("已复制：pip3 install esptool（在终端运行后点「刷新端口」）");
                }}
              >
                <Copy size={11} />
                复制安装命令
              </button>
            )}
          </div>
        </div>

        <div className="field-row">
          <select
            className="input"
            value={selectedPort}
            onChange={(e) => setSelectedPort(e.target.value)}
            disabled={Boolean(working)}
          >
            {status && status.usb_ports.length > 0 ? (
              status.usb_ports.map((p) => (
                <option key={p.port} value={p.port}>
                  {p.is_esp32s3 ? "★ " : ""}
                  {p.label} — {p.port}
                </option>
              ))
            ) : (
              <option value="">未检测到 USB-C 串口（请使用支持数据传输的 Type-C 线连接 NOTE4）</option>
            )}
          </select>
          <button
            className="btn btn-primary"
            onClick={handleProbe}
            disabled={Boolean(working) || !selectedPort || !status?.esptool_found}
          >
            <Cpu size={13} />
            {working === "probe" ? "体检中…" : "只读体检芯片"}
          </button>
        </div>

        {probe && (
          <div className="callout-tip" style={{ marginTop: 10, marginBottom: 0 }}>
            <strong>体检通过：</strong> {probe.chip} · MAC <code>{probe.mac ?? "--"}</code> · Flash{" "}
            <strong>{probe.flash_size ?? "16MB"}</strong>
          </div>
        )}

        <p className="card-desc" style={{ marginTop: 8, marginBottom: 0 }}>
          如果插线后识别不到串口：按住 NOTE4 <strong>正面圆形 BOOT 键</strong>，用卡针轻点一下左侧内凹 <strong>RESET 孔</strong>再松手，即可强制进入 ESP32-S3 下载模式（芯片 ROM 永不变砖）。
        </p>
      </div>

      {/* Step 2: Mandatory 16MB Factory Backup & Partition Analyzer */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <span className={`step-badge ${selectedBackup ? "done" : ""}`}>STEP 2</span>
            备份 16 MB 原厂完整固件（防变砖必做）
          </div>
          <button
            className="btn btn-accent"
            onClick={handleBackup}
            disabled={Boolean(working) || !selectedPort || !status?.esptool_found}
          >
            <Download size={13} />
            {working === "backup" ? "正在读取 16 MB…" : "一键备份原厂 16 MB"}
          </button>
        </div>

        <p className="card-desc">
          完整备份保存在 <code>{status?.backup_dir ?? "~/Documents/NOTE4-Backups"}</code>，包含原厂 Bootloader、分区表、NVS 配网/校准数据与原厂系统，并自动解析分区表判定是否支持<strong>双系统 OTA 切换</strong>。
        </p>

        {status && status.backups.length > 0 ? (
          <div className="status-list">
            {status.backups.map((b) => {
              const active = b.path === selectedBackupPath;
              return (
                <div
                  key={b.path}
                  className="status-item"
                  style={{
                    cursor: "pointer",
                    borderColor: active ? "var(--ink)" : undefined,
                    background: active ? "var(--surface-raised)" : undefined,
                  }}
                  onClick={() => setSelectedBackupPath(b.path)}
                >
                  <div className="status-meta">
                    <span className="status-name" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <HardDrive size={12} />
                      {b.filename}
                      {active && <span className="badge badge-ok">当前选中</span>}
                    </span>
                    <span className="status-reason">
                      {formatSize(b.size_bytes)} · {formatTime(b.created_at)}
                      {b.sha256 ? ` · SHA256 ${b.sha256.slice(0, 12)}…` : ""}
                    </span>
                    {b.analysis && (
                      <span className="status-reason" style={{ color: "var(--ink)" }}>
                        {b.analysis.dual_ota_supported ? "✓ " : "• "}
                        {b.analysis.summary}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <div className="callout-tip" style={{ marginBottom: 0 }}>
            还没有原厂备份。设备到手后第一步点右上角<strong>「一键备份原厂 16 MB」</strong>，未完成备份前下方刷机按钮会保持安全锁定。
          </div>
        )}

        {selectedBackup?.analysis && (
          <div style={{ marginTop: 10 }}>
            <button
              className="btn btn-ghost"
              style={{ fontSize: 11, padding: "4px 8px" }}
              onClick={() => setShowPartitions((v) => !v)}
            >
              {showPartitions ? "收起分区表详情" : `查看原厂分区表（${selectedBackup.analysis.entries.length} 个分区）`}
            </button>
            {showPartitions && (
              <div className="fw-partition-table">
                {selectedBackup.analysis.entries.map((p) => (
                  <div key={`${p.name}-${p.offset}`} className="fw-part-row">
                    <code>{p.name}</code>
                    <span>
                      {p.type_label}/{p.subtype_label}
                    </span>
                    <code>0x{p.offset.toString(16).toUpperCase()}</code>
                    <span>{formatSize(p.size)}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Step 3: Flash note4-link (Dual-OTA or Full) */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <span className="step-badge">STEP 3</span>
            刷入自研 note4-link 蓝牙 5.0 + USB-C 固件
          </div>
          {!status?.bundled_app_bin && (
            <button
              className="btn btn-ghost"
              style={{ fontSize: 11 }}
              onClick={() => {
                navigator.clipboard?.writeText(
                  "source ~/esp/esp-idf/export.sh && cd note4-link-firmware && ./scripts/build_firmware.sh"
                );
                onToast("已复制固件编译命令（首次需安装 ESP-IDF v5.4+）");
              }}
            >
              <Terminal size={11} />
              复制编译固件命令
            </button>
          )}
        </div>

        <div className="status-list" style={{ marginBottom: 10 }}>
          <div className="status-item">
            <div className="status-meta">
              <span className="status-name">双系统应用镜像 (note4-link-app.bin)</span>
              <span className="status-reason">
                {status?.bundled_app_bin
                  ? `已内置 · ${formatSize(status.bundled_app_size ?? 0)}`
                  : "尚未编译内置（可用 note4-link-firmware/scripts/build_firmware.sh 编译，或在下方填入本地 .bin 路径）"}
              </span>
            </div>
            <span className={`badge ${status?.bundled_app_bin ? "badge-ok" : ""}`}>
              {status?.bundled_app_bin ? "✓ 已就绪" : "待编译"}
            </span>
          </div>
        </div>

        <div className="field-row" style={{ marginBottom: 10 }}>
          <input
            className="input"
            placeholder="可选：手动指定 note4-link-app.bin 路径（留空则自动使用内置固件）"
            value={customAppBin}
            onChange={(e) => setCustomAppBin(e.target.value)}
            disabled={Boolean(working)}
          />
          <button
            className="btn btn-accent"
            onClick={handleFlashDual}
            disabled={
              Boolean(working) ||
              !selectedPort ||
              !selectedBackup ||
              !selectedBackup.analysis?.dual_ota_supported
            }
          >
            <Upload size={13} />
            {working === "flash_dual" ? "写入副槽中…" : "双系统无损写入（推荐）"}
          </button>
        </div>

        <div className="field-row">
          <input
            className="input"
            placeholder="可选：手动指定 note4-link-merged-0x0.bin 完整镜像路径"
            value={customMergedBin}
            onChange={(e) => setCustomMergedBin(e.target.value)}
            disabled={Boolean(working)}
          />
          <button
            className="btn"
            onClick={handleFlashFull}
            disabled={Boolean(working) || !selectedPort || !selectedBackup}
          >
            <Usb size={13} />
            {working === "flash_full" ? "全片刷写中…" : "完整镜像刷写 (0x0)"}
          </button>
        </div>
      </div>

      {/* Step 4: One-Click Verified Factory Restore */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <span className="step-badge">STEP 4</span>
            一键还原 16 MB 原厂固件
          </div>
          <button
            className="btn"
            onClick={handleRestore}
            disabled={Boolean(working) || !selectedPort || !selectedBackup}
          >
            <RotateCcw size={13} />
            {working === "restore" ? "正在还原原厂…" : "校验并还原所选备份"}
          </button>
        </div>
        <p className="card-desc" style={{ marginBottom: 0 }}>
          <ShieldCheck size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
          还原前会自动核对文件体积（16 MB）与 SHA-256 校验和，确保写回的是完好无损的原厂镜像。
        </p>
      </div>

      {/* Progress & Live Console */}
      {(progressPct != null || logs.length > 0 || errorMsg) && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Check size={13} />
              刷机与备份实时控制台
            </div>
            {progressPct != null && <span className="badge badge-ok">{progressPct}%</span>}
          </div>
          {progressPct != null && (
            <div className="fw-progress-track">
              <div className="fw-progress-fill" style={{ width: `${progressPct}%` }} />
            </div>
          )}
          {errorMsg && <div className="error-banner" style={{ marginBottom: 8 }}>{errorMsg}</div>}
          {logs.length > 0 && (
            <pre className="fw-console">{logs.join("\n")}</pre>
          )}
        </div>
      )}
    </>
  );
};
