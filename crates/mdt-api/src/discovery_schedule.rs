//! Only the automatic discovery worker waits here. Manual discovery and
//! ticket sync run independently, and an in-flight check can finish.
use mdt_net::device::DeviceMonitor;
use std::time::Duration;
use tokio::{
    sync::Notify,
    time::{Instant, sleep_until},
};

pub(super) async fn wait(device: &DeviceMonitor, wake: &Notify) {
    let mut changes = device.subscribe_background();
    // Anchor both deadlines to the previous check's completion. Switching
    // windows must neither restart the timer nor trigger extra checks.
    let start = Instant::now();
    let mut heartbeat = start + Duration::from_secs(45 + rand::random::<u64>() % 31);
    loop {
        let interval = if !device.mobile && device.backgrounded() {
            device.background_config().sync.interval_seconds()
        } else {
            Some(0)
        };
        let timer = async {
            match interval {
                None => std::future::pending().await,
                Some(0) => sleep_until(heartbeat).await,
                Some(seconds) => sleep_until(start + Duration::from_secs(seconds)).await,
            }
        };
        tokio::select! {
            biased;
            // Apply a pending focus or policy change before acting on a timer.
            _ = changes.changed() => {}
            // Coalesce setup/configuration notifications during a slowdown.
            _ = wake.notified() => heartbeat = Instant::now(),
            _ = timer => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdt_net::device::{BackgroundConfig, BackgroundSync};
    use tokio::time::timeout;

    fn configure(device: &DeviceMonitor, sync: BackgroundSync) {
        device.configure_background(BackgroundConfig {
            sync,
            ..Default::default()
        });
    }

    #[tokio::test(start_paused = true)]
    async fn normal_cadence_remains_for_defaults_and_phones() {
        for mobile in [false, true] {
            let device = DeviceMonitor::new(mobile);
            if mobile {
                // Phone foreground checks remain in the worker itself.
                configure(&device, BackgroundSync::Paused);
            }
            device.set_backgrounded(true);
            let wake = Notify::new();
            let start = Instant::now();
            timeout(Duration::from_secs(76), wait(&device, &wake))
                .await
                .unwrap();
            assert!(start.elapsed() >= Duration::from_secs(45));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn background_checks_respect_the_minimum_even_after_a_wake() {
        let device = DeviceMonitor::new(false);
        let wake = Notify::new();
        device.set_backgrounded(true);
        for (sync, seconds) in [
            (BackgroundSync::FiveMinutes, 300),
            (BackgroundSync::FifteenMinutes, 900),
        ] {
            configure(&device, sync);
            wake.notify_one();
            let start = Instant::now();
            timeout(Duration::from_secs(seconds + 1), wait(&device, &wake))
                .await
                .unwrap();
            assert!(start.elapsed() >= Duration::from_secs(seconds));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn quick_focus_changes_preserve_the_original_heartbeat() {
        let device = DeviceMonitor::new(false);
        configure(&device, BackgroundSync::FiveMinutes);
        let wake = Notify::new();
        let start = Instant::now();
        let check = wait(&device, &wake);
        tokio::pin!(check);
        for backgrounded in [true, false, true, false] {
            timeout(Duration::from_secs(10), &mut check)
                .await
                .unwrap_err();
            device.set_backgrounded(backgrounded);
        }
        timeout(Duration::from_secs(36), check).await.unwrap();
        assert!(start.elapsed() >= Duration::from_secs(45));
    }

    #[tokio::test(start_paused = true)]
    async fn pausing_a_pending_check_defers_it_until_focus_returns() {
        let device = DeviceMonitor::new(false);
        let wake = Notify::new();
        device.set_backgrounded(true);
        let check = wait(&device, &wake);
        tokio::pin!(check);
        timeout(Duration::from_secs(10), &mut check)
            .await
            .unwrap_err();
        configure(&device, BackgroundSync::Paused);
        wake.notify_one();
        timeout(Duration::from_secs(3600), &mut check)
            .await
            .unwrap_err();
        device.set_backgrounded(false);
        timeout(Duration::from_secs(1), check).await.unwrap();
        // A wake held during the pause was already consumed.
        timeout(Duration::from_secs(1), wait(&device, &wake))
            .await
            .unwrap_err();
        wake.notify_one();
        timeout(Duration::from_secs(1), wait(&device, &wake))
            .await
            .unwrap();
    }
}
