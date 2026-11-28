use std::sync::Arc;

/// Registers macOS `NSWorkspace` sleep/wake observers.
///
/// * `on_sleep` runs right before the Mac sleeps so the app can call `device.close()` and let the
///   NOTE4 cleanly return to its factory UI.
/// * `on_wake` runs after the Mac wakes so the companion can re-establish the saved connection
///   (previously nothing reconnected after sleep, leaving the device orphaned until a manual
///   reconnect).
#[cfg(target_os = "macos")]
pub fn install_macos_sleep_listener<F, W>(on_sleep: F, on_wake: W)
where
    F: Fn() + Send + Sync + 'static,
    W: Fn() + Send + Sync + 'static,
{
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification,
    };
    use objc2_foundation::NSNotification;
    use std::ptr::NonNull;

    let sleep_cb = Arc::new(on_sleep);
    let wake_cb = Arc::new(on_wake);
    unsafe {
        let workspace = NSWorkspace::sharedWorkspace();
        let center = workspace.notificationCenter();

        let sleep_block = RcBlock::new(move |_notif: NonNull<NSNotification>| {
            tracing::info!("macOS NSWorkspaceWillSleepNotification received — closing NOTE4 session");
            sleep_cb();
        });
        let sleep_observer: Retained<_> = center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceWillSleepNotification),
            None,
            None,
            &sleep_block,
        );

        let wake_block = RcBlock::new(move |_notif: NonNull<NSNotification>| {
            tracing::info!("macOS NSWorkspaceDidWakeNotification received — reconnecting NOTE4");
            wake_cb();
        });
        let wake_observer: Retained<_> = center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidWakeNotification),
            None,
            None,
            &wake_block,
        );

        // Keep the observers registered for the entire lifetime of the application process.
        std::mem::forget(sleep_observer);
        std::mem::forget(wake_observer);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn install_macos_sleep_listener<F, W>(_on_sleep: F, _on_wake: W)
where
    F: Fn() + Send + Sync + 'static,
    W: Fn() + Send + Sync + 'static,
{
}
