//! ADB device discovery, one-click APK provisioning, USB reverse tunneling,
//! and safe diagnostics for Xiaomi XiaoAi Touchscreen Speaker LX04.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const LX04_PACKAGE: &str = "com.lx04.aicompanion";
/// The AirPlay receiver, its own package so XiaoAi's 「退下」 (which force-stops the app on
/// screen) does not stop the music.
pub const LX04_AIRPLAY_PACKAGE: &str = "com.lx04.airplay";
pub const LX04_ACTIVITY: &str = "com.lx04.aicompanion/.MainActivity";
pub const LX04_SYNC_PORT: u16 = 47891;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdbDeviceAuthState {
    Ready,
    Unauthorized,
    Offline,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdbDeviceInfo {
    pub serial: String,
    pub auth_state: AdbDeviceAuthState,
    pub model: Option<String>,
    pub device_name: Option<String>,
    pub android_version: Option<String>,
    pub sdk_int: Option<u32>,
    pub screen_size: Option<String>,
    pub wifi_ip: Option<String>,
    pub app_installed: bool,
    pub app_version: Option<String>,
    pub reverse_active: bool,
    pub stay_awake_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lx04UsbProbeReport {
    pub adb_found: bool,
    pub adb_path: Option<String>,
    pub adb_version: Option<String>,
    pub bundled_apk_found: bool,
    pub bundled_apk_path: Option<String>,
    pub bundled_apk_size: Option<u64>,
    /// versionName of the companion APK this app installs ("2.12.0").
    pub bundled_apk_version: Option<String>,
    pub devices: Vec<AdbDeviceInfo>,
    /// LX04 speakers seen on USB that adb cannot talk to: USB debugging off, which on a stock
    /// (never flashed) unit cannot be turned on. Their USB serial numbers.
    #[serde(default)]
    pub stock_usb_devices: Vec<String>,
    pub hint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lx04SetupProgress {
    pub stage: String,
    pub percent: u8,
    pub message: String,
}

/// Resolves an executable `adb` binary without requiring user PATH tweaks or Homebrew.
pub fn find_adb_binary(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(res) = resource_dir {
        candidates.push(res.join("assets/bin/adb"));
        candidates.push(res.join("bin/adb"));
        candidates.push(res.join("adb"));
    }

    let manifest_bin = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/bin/adb");
    candidates.push(manifest_bin);

    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Library/Android/sdk/platform-tools/adb"));
        candidates.push(home.join("Android/Sdk/platform-tools/adb"));
    }

    candidates.push(PathBuf::from("/opt/homebrew/bin/adb"));
    candidates.push(PathBuf::from("/usr/local/bin/adb"));
    candidates.push(PathBuf::from("/usr/bin/adb"));

    for p in candidates {
        if p.is_file() {
            return Some(p);
        }
    }

    // Fallback to PATH lookup
    if let Ok(out) = Command::new("/usr/bin/which").arg("adb").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                let p = PathBuf::from(s);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Locates the bundled `lx04-companion.apk` shipped inside `.app/Contents/Resources` or dev workspace.
pub fn find_bundled_apk(resource_dir: Option<&Path>) -> Option<PathBuf> {
    find_bundled_named(resource_dir, "lx04-companion.apk")
}

/// Locates the bundled `lx04-airplay.apk` (the AirPlay receiver), next to the companion APK.
pub fn find_bundled_airplay_apk(resource_dir: Option<&Path>) -> Option<PathBuf> {
    find_bundled_named(resource_dir, "lx04-airplay.apk")
}

fn find_bundled_named(resource_dir: Option<&Path>, file: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(res) = resource_dir {
        candidates.push(res.join("assets/apk").join(file));
        candidates.push(res.join("apk").join(file));
        candidates.push(res.join(file));
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest_dir.join("assets/apk").join(file));
    candidates.push(manifest_dir.join("../../lx04-android-companion/build").join(file));

    candidates.into_iter().find(|p| p.is_file())
}

fn run_adb_with_timeout(adb: &Path, args: &[&str], timeout: Duration) -> Result<String> {
    use std::io::Read;

    let mut child = Command::new(adb)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("启动 adb 失败: {}", adb.display()))?;

    // Drain both pipes on background threads; otherwise output larger than the OS pipe
    // buffer (~64 KB, e.g. `dumpsys`) blocks adb from exiting and we would just time out.
    fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    }
    let out_reader = drain(child.stdout.take());
    let err_reader = drain(child.stderr.take());

    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("adb {:?} 执行超时（{}s）", args, timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(40));
    };

    let stdout = String::from_utf8_lossy(&out_reader.join().unwrap_or_default()).to_string();
    let stderr = String::from_utf8_lossy(&err_reader.join().unwrap_or_default()).to_string();
    if status.success() {
        Ok(stdout)
    } else {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            stdout.trim()
        };
        bail!("adb {:?} 执行失败: {}", args, detail);
    }
}

/// Marks Xiaomi's first-boot setup as done when it has not been and no Xiaomi account is on the
/// speaker. Needs the ROM's root adb (`pm disable` of another app's component).
const SKIP_XIAOMI_SETUP: &str = "if [ \"$(settings get secure initialized)\" != 1 ] \
&& ! dumpsys account | grep -q 'Account {name=.*type=com.xiaomi}'; then \
settings put secure initialized 1; settings put global device_provisioned 1; \
settings put secure user_setup_complete 1; \
pm disable com.xiaomi.mico.provision/.DefaultActivity >/dev/null; \
am force-stop com.xiaomi.mico.provision; echo skipped; fi";

fn run_adb_shell(adb: &Path, serial: &str, shell_cmd: &str) -> Option<String> {
    run_adb_with_timeout(adb, &["-s", serial, "shell", shell_cmd], Duration::from_secs(4))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn parse_adb_devices_output(raw: &str) -> Vec<(String, AdbDeviceAuthState, Option<String>)> {
    let mut list = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("List of devices")
            || trimmed.starts_with('*')
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(serial) = parts.next() else {
            continue;
        };
        let Some(state_str) = parts.next() else {
            continue;
        };
        let auth_state = match state_str {
            "device" => AdbDeviceAuthState::Ready,
            "unauthorized" => AdbDeviceAuthState::Unauthorized,
            "offline" => AdbDeviceAuthState::Offline,
            _ => AdbDeviceAuthState::Unknown,
        };
        let mut model = None;
        for token in parts {
            if let Some(m) = token.strip_prefix("model:") {
                model = Some(m.replace('_', " "));
            }
        }
        list.push((serial.to_string(), auth_state, model));
    }
    list
}

fn extract_wifi_ip(raw_ip_route: &str) -> Option<String> {
    // Matches "... src 192.168.1.88 ..." or "inet 192.168.1.88/24"
    let tokens: Vec<&str> = raw_ip_route.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if *tok == "src" {
            if let Some(ip) = tokens.get(i + 1) {
                if ip.split('.').count() == 4 && !ip.starts_with("127.") {
                    return Some((*ip).to_string());
                }
            }
        }
        if *tok == "inet" {
            if let Some(cidr) = tokens.get(i + 1) {
                let ip = cidr.split('/').next().unwrap_or(cidr);
                if ip.split('.').count() == 4 && !ip.starts_with("127.") {
                    return Some(ip.to_string());
                }
            }
        }
    }
    None
}

fn parse_app_version_from_dumpsys(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("versionName=") {
            let ver = rest.split_whitespace().next().unwrap_or("").trim();
            if !ver.is_empty() {
                return Some(ver.to_string());
            }
        }
    }
    None
}

/// versionName of the companion APK built alongside this app (from its manifest).
pub fn bundled_apk_version() -> Option<String> {
    const MANIFEST: &str = include_str!("../../../lx04-android-companion/AndroidManifest.xml");
    let rest = &MANIFEST[MANIFEST.find("android:versionName=\"")? + "android:versionName=\"".len()..];
    Some(rest[..rest.find('"')?].to_string())
}

/// USB serial numbers of attached devices whose USB product name is "LX04" (macOS: ioreg).
fn usb_lx04_serials() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("/usr/sbin/ioreg").args(["-p", "IOUSB", "-l", "-w0"]).output() else {
            return Vec::new();
        };
        parse_ioreg_lx04(&String::from_utf8_lossy(&out.stdout))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// Splits `ioreg -p IOUSB -l` into device blocks and keeps the serials of those named LX04.
fn parse_ioreg_lx04(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for block in text.split("+-o ") {
        let field = |key: &str| {
            block.lines().find_map(|l| {
                let l = l.trim_start_matches(|c: char| c == '|' || c.is_whitespace());
                let rest = l.strip_prefix(&format!("\"{key}\" = "))?;
                Some(rest.trim().trim_matches('"').to_string())
            })
        };
        if field("USB Product Name").as_deref() == Some("LX04") {
            if let Some(serial) = field("USB Serial Number") {
                if !out.contains(&serial) {
                    out.push(serial);
                }
            }
        }
    }
    out
}

/// Probes ADB availability, bundled APK status, and all currently attached USB Android devices.
pub fn probe_lx04_usb(resource_dir: Option<&Path>) -> Lx04UsbProbeReport {
    let adb_path = find_adb_binary(resource_dir);
    let apk_path = find_bundled_apk(resource_dir);
    let apk_size = apk_path
        .as_ref()
        .and_then(|p| std::fs::metadata(p).ok().map(|m| m.len()));

    let Some(adb) = adb_path.as_ref() else {
        return Lx04UsbProbeReport {
            adb_found: false,
            adb_path: None,
            adb_version: None,
            bundled_apk_found: apk_path.is_some(),
            bundled_apk_path: apk_path.map(|p| p.display().to_string()),
            bundled_apk_size: apk_size,
            bundled_apk_version: bundled_apk_version(),
            devices: Vec::new(),
            stock_usb_devices: usb_lx04_serials(),
            hint: "未找到 adb 工具。请安装 Android Platform Tools（brew install android-platform-tools）或使用官方打包版。".into(),
        };
    };

    let adb_version = run_adb_with_timeout(adb, &["version"], Duration::from_secs(3))
        .ok()
        .and_then(|out| out.lines().next().map(|l| l.trim().to_string()));

    let raw_devices = run_adb_with_timeout(adb, &["devices", "-l"], Duration::from_secs(6))
        .unwrap_or_default();
    let parsed = parse_adb_devices_output(&raw_devices);

    let mut devices = Vec::with_capacity(parsed.len());
    for (serial, auth_state, model_hint) in parsed {
        if auth_state != AdbDeviceAuthState::Ready {
            devices.push(AdbDeviceInfo {
                serial,
                auth_state,
                model: model_hint,
                device_name: None,
                android_version: None,
                sdk_int: None,
                screen_size: None,
                wifi_ip: None,
                app_installed: false,
                app_version: None,
                reverse_active: false,
                stay_awake_enabled: false,
            });
            continue;
        }

        let model = run_adb_shell(adb, &serial, "getprop ro.product.model").or(model_hint);
        let device_name = run_adb_shell(adb, &serial, "getprop ro.product.device");
        let android_version = run_adb_shell(adb, &serial, "getprop ro.build.version.release");
        let sdk_int = run_adb_shell(adb, &serial, "getprop ro.build.version.sdk")
            .and_then(|s| s.parse::<u32>().ok());
        let screen_size = run_adb_shell(adb, &serial, "wm size")
            .map(|s| s.replace("Physical size:", "").trim().to_string());
        let wifi_ip = run_adb_shell(adb, &serial, "ip addr show wlan0")
            .and_then(|s| extract_wifi_ip(&s))
            .or_else(|| {
                run_adb_shell(adb, &serial, "ip route").and_then(|s| extract_wifi_ip(&s))
            });
        let pkg_dump = run_adb_shell(adb, &serial, &format!("dumpsys package {LX04_PACKAGE}"));
        let app_version = pkg_dump.as_deref().and_then(parse_app_version_from_dumpsys);
        let app_installed = app_version.is_some()
            || run_adb_shell(adb, &serial, &format!("pm path {LX04_PACKAGE}"))
                .map(|s| s.contains("package:"))
                .unwrap_or(false);

        let reverse_list = run_adb_with_timeout(
            adb,
            &["-s", &serial, "reverse", "--list"],
            Duration::from_secs(3),
        )
        .unwrap_or_default();
        let reverse_active = reverse_list.contains(&format!("tcp:{LX04_SYNC_PORT}"));

        let stay_awake = run_adb_shell(adb, &serial, "settings get global stay_on_while_plugged_in")
            .and_then(|s| s.parse::<u32>().ok())
            .map(|v| v > 0)
            .unwrap_or(false);

        devices.push(AdbDeviceInfo {
            serial,
            auth_state,
            model,
            device_name,
            android_version,
            sdk_int,
            screen_size,
            wifi_ip,
            app_installed,
            app_version,
            reverse_active,
            stay_awake_enabled: stay_awake,
        });
    }

    let stock_usb_devices: Vec<String> = usb_lx04_serials()
        .into_iter()
        .filter(|usb| !devices.iter().any(|d| &d.serial == usb))
        .collect();

    let hint = if devices.is_empty() && !stock_usb_devices.is_empty() {
        "检测到小爱音箱 LX04，但它没有开启 USB 调试。原厂系统打不开 USB 调试，需要先刷入官改系统（见刷机说明），刷好后再回来一键装机。".into()
    } else if devices.is_empty() {
        "未检测到 USB 调试设备。请确认：① 已使用支持数据传输的 Micro-USB/Type-C 数据线（原装白线仅供电无数据芯）；② 音箱已开启「开发者选项 → USB 调试」。".into()
    } else if devices
        .iter()
        .any(|d| d.auth_state == AdbDeviceAuthState::Unauthorized)
    {
        "已检测到小爱音箱！请看音箱屏幕弹窗，勾选「一律允许使用这台计算机进行调试」并点击「确定」。".into()
    } else if let Some(ready) = devices
        .iter()
        .find(|d| d.auth_state == AdbDeviceAuthState::Ready)
    {
        if ready.app_installed {
            format!(
                "已就绪：{}（已安装小爱伴侣 {}），可直接 USB 专线或 Wi-Fi 无线连接。",
                ready.model.as_deref().unwrap_or(&ready.serial),
                ready.app_version.as_deref().unwrap_or("v2.0")
            )
        } else {
            format!(
                "已就绪：{}！尚未安装伴侣 APK，点击下方「一键装机并点亮屏幕」即可自动完成全部配置。",
                ready.model.as_deref().unwrap_or(&ready.serial)
            )
        }
    } else {
        "检测到设备但状态离线（offline），请重新插拔数据线或重启音箱后重试。".into()
    };

    Lx04UsbProbeReport {
        adb_found: true,
        adb_path: Some(adb.display().to_string()),
        adb_version,
        bundled_apk_found: apk_path.is_some(),
        bundled_apk_path: apk_path.map(|p| p.display().to_string()),
        bundled_apk_size: apk_size,
        bundled_apk_version: bundled_apk_version(),
        devices,
        stock_usb_devices,
        hint,
    }
}

/// Ensures `adb reverse tcp:<sync_port> tcp:<sync_port>` is active for the first ready USB device
/// (or a specific serial). Returns the serial of the tunneled device.
pub fn ensure_usb_reverse_tunnel(
    resource_dir: Option<&Path>,
    preferred_serial: Option<&str>,
    sync_port: u16,
) -> Result<String> {
    let adb = find_adb_binary(resource_dir)
        .ok_or_else(|| anyhow!("未找到 adb 工具，无法建立 USB 隧道"))?;
    let raw = run_adb_with_timeout(&adb, &["devices", "-l"], Duration::from_secs(4))?;
    let parsed = parse_adb_devices_output(&raw);

    let chosen = if let Some(pref) = preferred_serial.filter(|s| !s.trim().is_empty()) {
        parsed
            .iter()
            .find(|(s, st, _)| s == pref && *st == AdbDeviceAuthState::Ready)
            .map(|(s, _, _)| s.clone())
    } else {
        parsed
            .iter()
            .find(|(_, st, _)| *st == AdbDeviceAuthState::Ready)
            .map(|(s, _, _)| s.clone())
    };

    let Some(serial) = chosen else {
        if parsed
            .iter()
            .any(|(_, st, _)| *st == AdbDeviceAuthState::Unauthorized)
        {
            bail!("小爱音箱等待授权：请在音箱屏幕上勾选并点击「允许 USB 调试」");
        }
        bail!("未检测到已授权的 USB 设备");
    };

    let device_spec = format!("tcp:{LX04_SYNC_PORT}");
    let host_spec = format!("tcp:{sync_port}");
    run_adb_with_timeout(
        &adb,
        &["-s", &serial, "reverse", &device_spec, &host_spec],
        Duration::from_secs(4),
    )?;
    Ok(serial)
}

/// Wakes screen and brings `com.lx04.aicompanion/.MainActivity` to foreground via ADB.
pub fn wake_and_launch_app(
    resource_dir: Option<&Path>,
    serial: Option<&str>,
) -> Result<String> {
    let adb = find_adb_binary(resource_dir)
        .ok_or_else(|| anyhow!("未找到 adb 工具"))?;
    let target_serial = match serial.filter(|s| !s.trim().is_empty()) {
        Some(s) => s.to_string(),
        None => ensure_usb_reverse_tunnel(resource_dir, None, LX04_SYNC_PORT)?,
    };

    let _ = run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "shell", "input", "keyevent", "KEYCODE_WAKEUP"],
        Duration::from_secs(3),
    );
    run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "am",
            "start",
            "-n",
            LX04_ACTIVITY,
        ],
        Duration::from_secs(6),
    )?;
    Ok(target_serial)
}

/// Complete one-click LX04 provisioning flow:
/// 1. Verify USB authorized device
/// 2. Install/upgrade bundled `lx04-companion.apk`
/// 3. Apply safe keep-awake + Doze whitelist tweaks
/// 4. Set up `adb reverse tcp:47891 tcp:47891`
/// 5. Wake screen & launch the companion app
pub fn provision_lx04<F>(
    resource_dir: Option<&Path>,
    serial: Option<&str>,
    sync_port: u16,
    mut on_progress: F,
) -> Result<String>
where
    F: FnMut(Lx04SetupProgress),
{
    let mut emit = |stage: &str, percent: u8, message: &str| {
        on_progress(Lx04SetupProgress {
            stage: stage.into(),
            percent,
            message: message.into(),
        });
    };

    emit("check", 10, "正在检查 adb 工具与伴侣 APK 安装包…");
    let adb = find_adb_binary(resource_dir)
        .ok_or_else(|| anyhow!("未找到 adb 工具，请检查安装包完整性"))?;
    let apk = find_bundled_apk(resource_dir)
        .ok_or_else(|| anyhow!("未找到内置的 lx04-companion.apk，请先运行 build_apk.sh 编译"))?;

    emit("detect", 22, "正在识别已连接的 LX04 音箱…");
    let raw = run_adb_with_timeout(&adb, &["devices", "-l"], Duration::from_secs(5))?;
    let parsed = parse_adb_devices_output(&raw);
    let target_serial = match serial.filter(|s| !s.trim().is_empty()) {
        Some(s) => s.to_string(),
        None => parsed
            .iter()
            .find(|(_, st, _)| *st == AdbDeviceAuthState::Ready)
            .map(|(s, _, _)| s.clone())
            .ok_or_else(|| {
                if parsed
                    .iter()
                    .any(|(_, st, _)| *st == AdbDeviceAuthState::Unauthorized)
                {
                    anyhow!("音箱尚未授权调试：请先在 LX04 屏幕上点击「始终允许 USB 调试」再重试")
                } else {
                    anyhow!("未发现 USB 连接的 LX04 音箱，请检查是否使用支持传输数据的数据线")
                }
            })?,
    };

    // The AirPlay receiver first: the companion starts it as soon as it runs.
    if let Some(airplay) = find_bundled_airplay_apk(resource_dir) {
        emit("install", 38, "正在安装 AirPlay 音箱服务…");
        let airplay_str = airplay.to_string_lossy().to_string();
        let out = run_adb_with_timeout(
            &adb,
            &["-s", &target_serial, "install", "-r", "-d", &airplay_str],
            Duration::from_secs(60),
        )?;
        if !out.contains("Success") {
            let retry = run_adb_with_timeout(
                &adb,
                &["-s", &target_serial, "install", "-r", &airplay_str],
                Duration::from_secs(60),
            )?;
            if !retry.contains("Success") {
                bail!("AirPlay APK 安装未返回 Success: {}", retry.trim());
            }
        }
    }

    emit(
        "install",
        45,
        &format!("正在向 {} 安装小爱 AI 伴侣（约半分钟）…", target_serial),
    );
    let apk_str = apk.to_string_lossy().to_string();
    let install_out = run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "install", "-r", "-d", &apk_str],
        Duration::from_secs(40),
    )?;
    if !install_out.contains("Success") {
        // Retry once without -d for older Android pm variants that dislike downgrade flag
        let retry = run_adb_with_timeout(
            &adb,
            &["-s", &target_serial, "install", "-r", &apk_str],
            Duration::from_secs(40),
        )?;
        if !retry.contains("Success") {
            bail!("APK 安装未返回 Success: {}", retry.trim());
        }
    }

    emit("optimize", 68, "正在配置充电常亮、全屏免提示与后台保活白名单（安全可逆）…");
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "settings",
            "put",
            "global",
            "stay_on_while_plugged_in",
            "3",
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "settings",
            "put",
            "secure",
            "immersive_mode_confirmations",
            "confirmed",
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "dumpsys",
            "deviceidle",
            "whitelist",
            &format!("+{LX04_PACKAGE}"),
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "dumpsys",
            "deviceidle",
            "whitelist",
            &format!("+{LX04_AIRPLAY_PACKAGE}"),
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "appops",
            "set",
            LX04_AIRPLAY_PACKAGE,
            "RUN_IN_BACKGROUND",
            "allow",
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "appops",
            "set",
            LX04_PACKAGE,
            "RUN_IN_BACKGROUND",
            "allow",
        ],
        Duration::from_secs(4),
    );

    // A freshly flashed speaker stops at Xiaomi's first-boot setup (terms, Wi-Fi, "scan with the
    // Xiaomi app to add this speaker"). With nobody signed in yet, mark that setup as done, as it
    // does itself at the end, so the speaker starts straight into our app; the privacy consent is
    // left for whoever signs in later (登录小米账号 on the speaker puts the setup back).
    if let Some(out) = run_adb_shell(&adb, &target_serial, SKIP_XIAOMI_SETUP) {
        if out.contains("skipped") {
            emit("xiaomi", 80, "已跳过小米开机登录，之后可在音箱菜单里「登录小米账号」");
        }
    }

    emit("tunnel", 82, "正在打通 USB 极速专线（adb reverse）…");
    // The LX04 app always dials 127.0.0.1:47891; map it to whatever port the Mac server actually bound.
    let device_spec = format!("tcp:{LX04_SYNC_PORT}");
    let host_spec = format!("tcp:{sync_port}");
    run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "reverse", &device_spec, &host_spec],
        Duration::from_secs(5),
    )?;

    emit("launch", 94, "正在唤醒小爱屏幕并启动 AI 伴侣界面…");
    let _ = run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "shell", "input", "keyevent", "KEYCODE_WAKEUP"],
        Duration::from_secs(3),
    );
    run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "am",
            "start",
            "-n",
            LX04_ACTIVITY,
        ],
        Duration::from_secs(8),
    )?;

    emit("done", 100, "装机完成！小爱音箱正在自动握手并点亮 800×480 彩屏。");
    Ok(target_serial)
}

/// Cleanly removes our companion APK and restores stay-awake setting to default.
pub fn uninstall_lx04(resource_dir: Option<&Path>, serial: Option<&str>) -> Result<String> {
    let adb = find_adb_binary(resource_dir)
        .ok_or_else(|| anyhow!("未找到 adb 工具"))?;
    let raw = run_adb_with_timeout(&adb, &["devices", "-l"], Duration::from_secs(5))?;
    let parsed = parse_adb_devices_output(&raw);
    let target_serial = match serial.filter(|s| !s.trim().is_empty()) {
        Some(s) => s.to_string(),
        None => parsed
            .iter()
            .find(|(_, st, _)| *st == AdbDeviceAuthState::Ready)
            .map(|(s, _, _)| s.clone())
            .ok_or_else(|| anyhow!("未检测到已授权的 USB 设备"))?,
    };

    let _ = run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "reverse", "--remove-all"],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &[
            "-s",
            &target_serial,
            "shell",
            "settings",
            "put",
            "global",
            "stay_on_while_plugged_in",
            "0",
        ],
        Duration::from_secs(4),
    );
    let _ = run_adb_with_timeout(
        &adb,
        &["-s", &target_serial, "uninstall", LX04_PACKAGE],
        Duration::from_secs(20),
    );
    Ok(format!("已从 {} 完整卸载小爱 AI 伴侣并恢复常亮设置", target_serial))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_output_accurately() {
        let sample = "\
List of devices attached
* daemon not running; starting now at tcp:5037
* daemon started successfully
0123456789ABCDEF       device usb:1-1 product:lx04 model:LX04_XiaoAi device:lx04 transport_id:2
emulator-5554          unauthorized transport_id:3
192.168.1.55:5555      offline transport_id:4
";
        let list = parse_adb_devices_output(sample);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].0, "0123456789ABCDEF");
        assert_eq!(list[0].1, AdbDeviceAuthState::Ready);
        assert_eq!(list[0].2.as_deref(), Some("LX04 XiaoAi"));
        assert_eq!(list[1].1, AdbDeviceAuthState::Unauthorized);
        assert_eq!(list[2].1, AdbDeviceAuthState::Offline);
    }

    #[test]
    fn extracts_wifi_ip_from_ip_addr_and_route() {
        assert_eq!(
            extract_wifi_ip("inet 192.168.31.104/24 brd 192.168.31.255 scope global wlan0"),
            Some("192.168.31.104".to_string())
        );
        assert_eq!(
            extract_wifi_ip("192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.88"),
            Some("192.168.1.88".to_string())
        );
        assert_eq!(extract_wifi_ip("inet 127.0.0.1/8 scope host lo"), None);
    }

    #[test]
    fn parses_package_version_name() {
        let dump = "  Package [com.lx04.aicompanion] (abc):\n    versionCode=2 minSdk=24 targetSdk=27\n    versionName=2.0.0\n";
        assert_eq!(
            parse_app_version_from_dumpsys(dump),
            Some("2.0.0".to_string())
        );
    }
}

#[cfg(test)]
mod usb_tests {
    use super::*;

    #[test]
    fn finds_lx04_in_ioreg_and_reads_the_bundled_version() {
        let text = r#"
+-o Root  <class IORegistryEntry, id 0x100000100>
  +-o LX04@00100000  <class IOUSBHostDevice>
  |   {
  |     "USB Product Name" = "LX04"
  |     "USB Serial Number" = "21065/C0VF10905"
  |   }
  +-o Magic Keyboard@00200000  <class IOUSBHostDevice>
  |   {
  |     "USB Product Name" = "Magic Keyboard"
  |     "USB Serial Number" = "F0T1234"
  |   }
"#;
        assert_eq!(parse_ioreg_lx04(text), vec!["21065/C0VF10905".to_string()]);
        // Nested under a hub, as ioreg prints it.
        let nested = "+-o Hub\n  | | +-o LX04@1  <class IOUSBHostDevice>\n  | |     \"USB Product Name\" = \"LX04\"\n  | |     \"USB Serial Number\" = \"A/B\"\n";
        assert_eq!(parse_ioreg_lx04(nested), vec!["A/B".to_string()]);
        if let Ok(o) = Command::new("/usr/sbin/ioreg").args(["-p", "IOUSB", "-l", "-w0"]).output() {
            println!("attached LX04: {:?}", parse_ioreg_lx04(&String::from_utf8_lossy(&o.stdout)));
        }
        let v = bundled_apk_version().unwrap();
        assert!(v.split('.').count() >= 2, "{v}");
    }
}
