//! Ephemeral OS observations. Never infer Wi-Fi or charging from saved settings.
use crate::seeding::Power;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const MAX_AGE: Duration = Duration::from_secs(45);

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
        }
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
