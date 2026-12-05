//! Listen-only BLE check: does this Mac hear an LX04 advertising the companion service?
//! Never connects, so a running USB / Wi-Fi link is untouched.
//!   cargo run --example ble_scan [seconds]
use btleplug::api::{Central, Manager as _, Peripheral as _, ScanFilter};
use btleplug::platform::Manager;
use std::time::Duration;
use zectrix_note4_companion_lib::ble_bridge::{TAG_COMPANY_ID, SERVICE};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(12);
    let manager = Manager::new().await?;
    let adapters = manager.adapters().await?;
    let Some(central) = adapters.into_iter().next() else {
        println!("没有可用的蓝牙适配器（可能是没有蓝牙权限）");
        return Ok(());
    };
    println!("扫描 {secs} 秒，只找带伴侣服务 {SERVICE} 的设备…");
    central.start_scan(ScanFilter { services: vec![SERVICE] }).await?;
    tokio::time::sleep(Duration::from_secs(secs)).await;
    central.stop_scan().await?;
    let mut found = 0;
    for p in central.peripherals().await? {
        if let Some(props) = p.properties().await? {
            if props.services.contains(&SERVICE) {
                found += 1;
                let tag: Option<String> = props
                    .manufacturer_data
                    .get(&TAG_COMPANY_ID)
                    .map(|d| d.iter().map(|b| format!("{b:02x}")).collect());
                println!("找到：信号={:?} dBm 配对指纹={}", props.rssi, tag.as_deref().unwrap_or("（没有，旧版音箱 App）"));
            }
        }
    }
    println!("共找到 {found} 台");
    Ok(())
}
