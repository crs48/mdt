//! OS observations and desktop background preferences. Never infer Wi-Fi,
//! charging or current focus from saved settings.
use crate::seeding::Power;
use serde::{Deserialize, Serialize};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::sync::watch;

const MAX_AGE: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundUpload {
    #[default]
    Default,
    Light,
    Minimal,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundConnections {
    #[default]
    Default,
    One,
    Two,
    Four,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundSync {
    #[default]
    Default,
    FiveMinutes,
    FifteenMinutes,
    Paused,
}

impl BackgroundSync {
    pub fn interval_seconds(self) -> Option<u64> {
        match self {
            Self::Default => Some(0),
            Self::FiveMinutes => Some(300),
            Self::FifteenMinutes => Some(900),
            Self::Paused => None,
        }
    }
}

/// Only the preferences are persisted by the host. Focus is session-local.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackgroundConfig {
    pub upload: BackgroundUpload,
    pub connections: BackgroundConnections,
    pub sync: BackgroundSync,
    pub release_previews: bool,
}

struct Background {
    config: BackgroundConfig,
    backgrounded: bool,
    upload_changed: Instant,
}

impl Background {
    fn effective(&self) -> BackgroundConfig {
        if self.backgrounded {
            self.config
        } else {
            BackgroundConfig::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    #[default]
    Unknown,
    Offline,
    Wifi,
    Cellular,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conditions {
    pub power: Power,
    pub connection: Connection,
    pub expensive: bool,
    pub constrained: bool,
    pub low_power: bool,
    pub foreground: bool,
}
impl Conditions {
    pub fn pause_reason(self) -> Option<&'static str> {
        if !self.foreground {
            Some("App is in the background")
        } else if self.power != Power::External {
            Some("Connect your phone to power")
        } else if self.connection != Connection::Wifi {
            Some("Connect to Wi-Fi")
        } else if self.expensive || self.constrained {
            Some("Wi-Fi is metered or in Low Data Mode")
        } else if self.low_power {
            Some("Turn off Low Power Mode to seed")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Observation {
    conditions: Conditions,
    at: Instant,
}

pub struct DeviceMonitor {
    pub mobile: bool,
    observations: watch::Sender<Option<Observation>>,
    background: Mutex<Background>,
    background_changes: watch::Sender<()>,
}
impl Default for DeviceMonitor {
    fn default() -> Self {
        Self::new(cfg!(any(target_os = "ios", target_os = "android")))
    }
}
impl DeviceMonitor {
    pub fn new(mobile: bool) -> Self {
        Self {
            mobile,
            observations: watch::channel(None).0,
            background: Mutex::new(Background {
                config: BackgroundConfig::default(),
                backgrounded: false,
                upload_changed: Instant::now(),
            }),
            background_changes: watch::channel(()).0,
        }
    }

    pub fn configure_background(&self, config: BackgroundConfig) {
        self.update_background(|state| state.config = config);
    }

    /// Desktop window focus only. Phones use the native Conditions below.
    pub fn set_backgrounded(&self, value: bool) {
        if !self.mobile {
            self.update_background(|state| state.backgrounded = value);
        }
    }

    fn update_background(&self, change: impl FnOnce(&mut Background)) {
        let mut state = self.background.lock().unwrap();
        let previous = (state.config, state.backgrounded);
        let upload = state.effective().upload;
        change(&mut state);
        if previous == (state.config, state.backgrounded) {
            return;
        }
        if state.effective().upload != upload {
            state.upload_changed = Instant::now();
        }
        drop(state);
        self.background_changes.send_replace(());
    }

    pub fn background_config(&self) -> BackgroundConfig {
        self.background.lock().unwrap().config
    }

    pub fn backgrounded(&self) -> bool {
        self.background.lock().unwrap().backgrounded
    }

    pub fn subscribe_background(&self) -> watch::Receiver<()> {
        self.background_changes.subscribe()
    }

    pub(crate) fn effective_background(&self) -> (BackgroundConfig, Instant) {
        let state = self.background.lock().unwrap();
        (state.effective(), state.upload_changed)
    }

    /// Called by native plugin events, not exposed as an agent/webview command.
    pub fn observe(&self, conditions: Conditions) {
        self.observations.send_replace(Some(Observation {
            conditions,
            at: Instant::now(),
        }));
    }
    pub fn current(&self) -> Option<Conditions> {
        self.observations
            .borrow()
            .filter(|value| value.at.elapsed() <= MAX_AGE)
            .map(|value| value.conditions)
    }
    pub fn pause_reason(&self) -> Option<&'static str> {
        if !self.mobile {
            return None;
        }
        match self.current() {
            Some(conditions) => conditions.pause_reason(),
            None => Some("Waiting for current power and Wi-Fi status"),
        }
    }
    pub(crate) fn subscribe(&self) -> watch::Receiver<Option<Observation>> {
        self.observations.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_preferences_round_trip_through_toml() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let config = BackgroundConfig {
            upload: BackgroundUpload::Light,
            connections: BackgroundConnections::Four,
            sync: BackgroundSync::FiveMinutes,
            release_previews: true,
        };
        mdt_core::settings::save(root.path(), "background", &config)?;
        let loaded =
            mdt_core::settings::load(root.path(), "background", BackgroundConfig::default)?;
        assert_eq!(loaded, config);
        Ok(())
    }

    #[test]
    fn desktop_background_preferences_are_explicit_and_changes_are_observable() {
        let monitor = DeviceMonitor::new(false);
        let mut changes = monitor.subscribe_background();
        let config: BackgroundConfig = serde_json::from_value(serde_json::json!({
            "upload": "minimal", "connections": "two",
            "sync": "fifteen_minutes", "release_previews": true
        }))
        .unwrap();
        assert_eq!(config.sync.interval_seconds(), Some(900));
        assert_eq!(BackgroundSync::FiveMinutes.interval_seconds(), Some(300));
        assert_eq!(BackgroundSync::Default.interval_seconds(), Some(0));
        assert_eq!(BackgroundSync::Paused.interval_seconds(), None);
        let mut invalid = serde_json::to_value(config).unwrap();
        invalid["backgrounded"] = true.into();
        assert!(serde_json::from_value::<BackgroundConfig>(invalid).is_err());

        monitor.configure_background(config);
        assert!(changes.has_changed().unwrap());
        changes.mark_unchanged();
        assert_eq!(monitor.background_config(), config);
        assert_eq!(
            monitor.effective_background().0,
            BackgroundConfig::default()
        );
        monitor.configure_background(config);
        monitor.set_backgrounded(false);
        assert!(!changes.has_changed().unwrap());
        monitor.set_backgrounded(true);
        assert!(changes.has_changed().unwrap());
        assert!(monitor.backgrounded());
        assert_eq!(monitor.effective_background().0, config);

        let mobile = DeviceMonitor::new(true);
        mobile.configure_background(config);
        mobile.set_backgrounded(true);
        assert!(!mobile.backgrounded());
        assert_eq!(mobile.effective_background().0, BackgroundConfig::default());
    }

    #[test]
    fn unknown_and_stale_observations_never_allow_mobile_seeding() {
        let monitor = DeviceMonitor::new(true);
        assert!(monitor.pause_reason().is_some());
        let conditions = Conditions {
            power: Power::External,
            connection: Connection::Wifi,
            expensive: false,
            constrained: false,
            low_power: false,
            foreground: true,
        };
        monitor.observe(conditions);
        assert!(monitor.pause_reason().is_none());
        monitor.observations.send_replace(Some(Observation {
            conditions,
            at: Instant::now() - MAX_AGE - Duration::from_secs(1),
        }));
        assert!(monitor.pause_reason().is_some());
    }
}
