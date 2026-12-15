//! Local serving budgets. They do not advertise availability or promise custody.
use crate::device::{
    BackgroundConfig, BackgroundConnections, BackgroundUpload, Conditions, DeviceMonitor,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    Off,
    Light,
    /// Only serve with confirmed external power, at the light budget.
    Plugged,
    Full,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Network {
    #[default]
    Unknown,
    Metered,
    Unmetered,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub mode: Mode,
    pub network: Network,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    External,
    Battery,
    Unknown,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub connections: usize,
    pub session_bytes: u64,
    pub burst_bytes: u64,
    pub bytes_per_minute: u64,
    pub requests_per_minute: u64,
}

impl Limits {
    fn capped(mut self, background: BackgroundConfig) -> Self {
        self.connections = match background.connections {
            BackgroundConnections::Default => self.connections,
            BackgroundConnections::One => self.connections.min(1),
            BackgroundConnections::Two => self.connections.min(2),
            BackgroundConnections::Four => self.connections.min(4),
        };
        // Pause freezes the bucket. Only the effective serving limits become
        // zero, so resuming never grants another burst.
        let (rate, burst) = match background.upload {
            BackgroundUpload::Default | BackgroundUpload::Paused => return self,
            BackgroundUpload::Light => (MIB, 8 * MIB),
            BackgroundUpload::Minimal => (MIB / 4, MIB),
        };
        self.bytes_per_minute = self.bytes_per_minute.min(rate);
        self.burst_bytes = self.burst_bytes.min(burst);
        self.session_bytes = self.session_bytes.min(burst);
        self
    }
}

impl Config {
    pub fn limits(self, power: Power) -> Limits {
        if self.mode == Mode::Off || (self.mode == Mode::Plugged && power != Power::External) {
            return Limits::default();
        }
        // Full explicitly asserts a provisioned seeder. Auto never guesses that an
        // unknown network is unmetered or that an unknown power source is mains.
        let full = self.network == Network::Unmetered
            && (self.mode == Mode::Full || (self.mode == Mode::Auto && power == Power::External));
        if full {
            Limits {
                connections: 16,
                session_bytes: 128 * MIB,
                burst_bytes: 256 * MIB,
                bytes_per_minute: 64 * MIB,
                requests_per_minute: 600,
            }
        } else {
            Limits {
                connections: 2,
                session_bytes: 8 * MIB,
                burst_bytes: 8 * MIB,
                bytes_per_minute: MIB,
                requests_per_minute: 60,
            }
        }
    }
}
#[derive(Serialize)]
pub struct Status {
    pub config: Config,
    pub power: Power,
    pub limits: Limits,
    pub remaining_burst_bytes: u64,
    pub mobile: bool,
    pub conditions: Option<Conditions>,
    pub paused_reason: Option<String>,
}

impl Status {
    pub(crate) fn dedicated(&self) -> bool {
        !self.mobile
            && self.config.mode == Mode::Full
            && self.config.network == Network::Unmetered
            && self.limits == self.config.limits(self.power)
    }
}

struct State {
    device: Arc<DeviceMonitor>,
    background: BackgroundConfig,
    config: Config,
    power: Power,
    bytes: f64,
    requests: f64,
    updated: Instant,
}
pub(crate) struct Controller(Mutex<State>);
impl State {
    fn pause_reason(&self) -> Option<&'static str> {
        if self.config.mode == Mode::Off {
            Some("Seeding is turned off")
        } else if self.background.upload == BackgroundUpload::Paused {
            Some("Sharing is paused while MDT is in the background")
        } else if !self.device.mobile && self.config.mode == Mode::Plugged {
            match self.power {
                Power::Battery => Some("Waiting for external power"),
                Power::Unknown => Some("Cannot confirm external power on this device"),
                Power::External => None,
            }
        } else {
            self.device.pause_reason()
        }
    }

    fn limits(&self) -> Limits {
        if self.pause_reason().is_some() {
            return Limits::default();
        }
        self.budget_limits()
    }
    fn budget_limits(&self) -> Limits {
        if self.device.mobile && self.config.mode != Mode::Off {
            return Limits {
                connections: 2,
                session_bytes: 64 * MIB,
                burst_bytes: 64 * MIB,
                bytes_per_minute: 8 * MIB,
                requests_per_minute: 120,
            };
        }
        // A power pause freezes the light bucket. Start with its normal
        // allowance, even when launched on battery, and respect background caps.
        let power = if self.config.mode == Mode::Plugged {
            Power::External
        } else {
            self.power
        };
        self.config.limits(power).capped(self.background)
    }
}
impl Controller {
    #[cfg(test)]
    pub fn new(config: Config, power: Power) -> Self {
        Self::with_device(config, power, Arc::new(DeviceMonitor::new(false)))
    }
    pub fn with_device(config: Config, power: Power, device: Arc<DeviceMonitor>) -> Self {
        let mut state = State {
            background: device.effective_background().0,
            device,
            config,
            power,
            bytes: 0.,
            requests: 0.,
            updated: Instant::now(),
        };
        // Pausing does not reset the token bucket. Repeated power changes cannot
        // replenish it, and resuming does not require waiting for the first token.
        let limits = state.budget_limits();
        state.bytes = limits.burst_bytes as f64;
        state.requests = limits.requests_per_minute as f64;
        Self(Mutex::new(state))
    }
    fn update(state: &mut State, now: Instant) {
        let (background, changed) = state.device.effective_background();
        state.background = background;
        // An explicit pause freezes remaining credit. It neither destroys the
        // balance nor accrues credit while off; toggling cannot refill a bucket.
        if state.config.mode == Mode::Off
            || background.upload == BackgroundUpload::Paused
            || (!state.device.mobile
                && state.config.mode == Mode::Plugged
                && state.power != Power::External)
        {
            state.updated = now;
            return;
        }
        // Focus events can coalesce between reads. Never refill at foreground
        // rates for time spent under a background cap or pause.
        let elapsed = now
            .saturating_duration_since(state.updated.max(changed))
            .as_secs_f64()
            / 60.;
        let limits = state.budget_limits();
        state.bytes =
            (state.bytes + elapsed * limits.bytes_per_minute as f64).min(limits.burst_bytes as f64);
        state.requests = (state.requests + elapsed * limits.requests_per_minute as f64)
            .min(limits.requests_per_minute as f64);
        state.updated = now;
    }
    pub fn status(&self) -> Status {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        Status {
            config: state.config,
            power: if state.device.mobile {
                state
                    .device
                    .current()
                    .map(|v| v.power)
                    .unwrap_or(Power::Unknown)
            } else {
                state.power
            },
            mobile: state.device.mobile,
            conditions: state.device.current(),
            paused_reason: state.pause_reason().map(str::to_owned),
            limits: state.limits(),
            remaining_burst_bytes: state.bytes as u64,
        }
    }

    // An ordinary focus change must not cancel existing jobs. Only retire
    // handlers when a background connection cap or pause is actually in force.
    pub fn background_connection_limit(&self) -> Option<usize> {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        (state.background.connections != BackgroundConnections::Default
            || state.background.upload == BackgroundUpload::Paused)
            .then(|| state.limits().connections)
    }

    pub fn configure(&self, config: Config) {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        state.config = config;
        Self::update(&mut state, Instant::now());
    }
    pub fn power(&self, power: Power) {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        state.power = power;
        Self::update(&mut state, Instant::now());
    }
    pub fn request(&self) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        ensure!(
            state.limits().connections > 0 && state.requests >= 1.,
            "Seeding request budget exhausted"
        );
        state.requests -= 1.;
        Ok(())
    }
    pub fn reserve(&self, bytes: u64, session_bytes: &mut u64) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        let limits = state.limits();
        let total = session_bytes
            .checked_add(bytes)
            .ok_or_else(|| anyhow::anyhow!("Seeding byte limit exceeded"))?;
        ensure!(
            limits.connections > 0 && total <= limits.session_bytes && state.bytes >= bytes as f64,
            "Seeding byte budget exhausted"
        );
        state.bytes -= bytes as f64;
        *session_bytes = total;
        Ok(())
    }
    // Recheck during long transfers, including a power change or explicit off.
    pub fn allows(&self, reserved_session_bytes: u64) -> bool {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        let limits = state.limits();
        limits.connections > 0 && reserved_session_bytes <= limits.session_bytes
    }
}

pub async fn detect_power() -> Power {
    #[cfg(target_os = "macos")]
    {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            tokio::process::Command::new("/usr/bin/pmset")
                .args(["-g", "batt"])
                .kill_on_drop(true)
                .output(),
        )
        .await;
        if let Ok(Ok(output)) = result
            && output.status.success()
        {
            return parse_macos_power(&String::from_utf8_lossy(&output.stdout));
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(mut entries) = tokio::fs::read_dir("/sys/class/power_supply").await {
            let mut battery = false;
            while let Ok(Some(entry)) = entries.next_entry().await {
                let path = entry.path();
                let kind = tokio::fs::read_to_string(path.join("type"))
                    .await
                    .unwrap_or_default();
                if matches!(kind.trim(), "Mains" | "USB" | "USB_C")
                    && tokio::fs::read_to_string(path.join("online"))
                        .await
                        .unwrap_or_default()
                        .trim()
                        == "1"
                {
                    return Power::External;
                }
                battery |= kind.trim() == "Battery";
            }
            if battery {
                return Power::Battery;
            }
        }
    }
    Power::Unknown
}
#[cfg(any(target_os = "macos", test))]
fn parse_macos_power(output: &str) -> Power {
    match output.lines().next().unwrap_or_default() {
        line if line.contains("'AC Power'") => Power::External,
        line if line.contains("'Battery Power'") => Power::Battery,
        _ => Power::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Connection;

    #[test]
    fn desktop_caps_restrict_existing_limits_and_restore_without_refilling() {
        let device = Arc::new(DeviceMonitor::new(false));
        let full = Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        };
        let controller = Controller::with_device(full, Power::External, device.clone());
        let mut preferences = BackgroundConfig {
            upload: BackgroundUpload::Light,
            connections: BackgroundConnections::Four,
            ..BackgroundConfig::default()
        };
        device.configure_background(preferences);
        assert_eq!(controller.status().limits, full.limits(Power::External));
        assert!(controller.status().dedicated());
        assert_eq!(controller.background_connection_limit(), None);
        device.set_backgrounded(true);
        let light = controller.status();
        assert!(!light.dedicated());
        assert_eq!(controller.background_connection_limit(), Some(4));
        assert_eq!(light.config.mode, Mode::Full);
        assert_eq!(light.limits.connections, 4);
        assert_eq!(light.limits.bytes_per_minute, MIB);
        assert_eq!(light.remaining_burst_bytes, 8 * MIB);
        assert!(!controller.allows(9 * MIB));

        preferences.upload = BackgroundUpload::Minimal;
        preferences.connections = BackgroundConnections::One;
        device.configure_background(preferences);
        let minimal = controller.status();
        assert_eq!(minimal.limits.connections, 1);
        assert_eq!(minimal.limits.bytes_per_minute, MIB / 4);
        assert_eq!(minimal.remaining_burst_bytes, MIB);
        assert!(!controller.allows(2 * MIB));
        controller.reserve(MIB, &mut 0).unwrap();
        {
            let mut state = controller.0.lock().unwrap();
            let minute = state.updated + std::time::Duration::from_secs(60);
            Controller::update(&mut state, minute);
            assert_eq!(state.bytes, (MIB / 4) as f64);
        }
        device.set_backgrounded(false);
        assert_eq!(controller.status().limits, full.limits(Power::External));
        assert!(controller.status().dedicated());
        assert!(controller.reserve(2 * MIB, &mut 0).is_err());

        controller.configure(Config::default());
        preferences.connections = BackgroundConnections::Four;
        device.configure_background(preferences);
        device.set_backgrounded(true);
        assert_eq!(controller.status().limits.connections, 2);
        controller.configure(Config {
            mode: Mode::Off,
            ..full
        });
        assert_eq!(controller.status().limits, Limits::default());
        device.set_backgrounded(false);
        assert!(!controller.allows(0));
    }

    #[test]
    fn desktop_pause_stops_live_streams_and_does_not_accumulate_credit() {
        let device = Arc::new(DeviceMonitor::new(false));
        let controller =
            Controller::with_device(Config::default(), Power::External, device.clone());
        controller.reserve(8 * MIB, &mut 0).unwrap();
        assert!(controller.allows(8 * MIB));
        device.configure_background(BackgroundConfig {
            upload: BackgroundUpload::Paused,
            ..BackgroundConfig::default()
        });
        device.set_backgrounded(true);
        assert!(!controller.allows(8 * MIB));
        assert!(controller.request().is_err());
        assert!(controller.reserve(1, &mut 0).is_err());
        let paused = controller.status();
        assert_eq!(controller.background_connection_limit(), Some(0));
        assert!(paused.paused_reason.unwrap().contains("background"));
        assert_eq!(paused.limits, Limits::default());
        {
            let mut state = controller.0.lock().unwrap();
            let balance = state.bytes;
            let later = state.updated + std::time::Duration::from_secs(600);
            Controller::update(&mut state, later);
            assert_eq!(state.bytes, balance);
            // Simulate a long idle pause with no polling until foreground.
            state.updated = Instant::now() - std::time::Duration::from_secs(600);
        }
        device.set_backgrounded(false);
        assert!(controller.status().paused_reason.is_none());
        assert!(controller.reserve(MIB, &mut 0).is_err());
        assert!(controller.request().is_ok());
    }

    fn eligible() -> Conditions {
        Conditions {
            power: Power::External,
            connection: Connection::Wifi,
            expensive: false,
            constrained: false,
            low_power: false,
            foreground: true,
        }
    }

    #[test]
    fn explicit_pause_preserves_credit_without_refilling_it() {
        let full = Config {
            mode: Mode::Full,
            network: Network::Unmetered,
        };
        let controller = Controller::new(full, Power::External);
        controller.reserve(100 * MIB, &mut 0).unwrap();
        controller.request().unwrap();
        controller.configure(Config {
            mode: Mode::Off,
            ..full
        });
        assert!(controller.request().is_err());
        let mut state = controller.0.lock().unwrap();
        let before = (state.bytes, state.requests);
        let after_pause = state.updated + std::time::Duration::from_secs(600);
        Controller::update(&mut state, after_pause);
        assert_eq!((state.bytes, state.requests), before);
        // Restore the same instant without granting elapsed pause time.
        state.config = full;
        Controller::update(&mut state, after_pause);
        assert_eq!((state.bytes, state.requests), before);
        state.updated = Instant::now();
        drop(state);
        controller.request().unwrap();
        controller.reserve(MIB, &mut 0).unwrap();

        let exhausted = Controller::new(Config::default(), Power::Unknown);
        for _ in 0..60 {
            exhausted.request().unwrap();
        }
        exhausted.reserve(8 * MIB, &mut 0).unwrap();
        exhausted.configure(Config {
            mode: Mode::Off,
            ..Config::default()
        });
        exhausted.configure(Config::default());
        assert!(exhausted.request().is_err());
        assert!(exhausted.reserve(MIB, &mut 0).is_err());
    }

    #[test]
    fn mobile_requires_every_os_condition_regardless_of_saved_settings() {
        let good = eligible();
        let blocked = [
            Conditions {
                power: Power::Battery,
                ..good
            },
            Conditions {
                power: Power::Unknown,
                ..good
            },
            Conditions {
                connection: Connection::Unknown,
                ..good
            },
            Conditions {
                connection: Connection::Offline,
                ..good
            },
            Conditions {
                connection: Connection::Cellular,
                ..good
            },
            Conditions {
                connection: Connection::Other,
                ..good
            },
            Conditions {
                expensive: true,
                ..good
            },
            Conditions {
                constrained: true,
                ..good
            },
            Conditions {
                low_power: true,
                ..good
            },
            Conditions {
                foreground: false,
                ..good
            },
        ];
        for mode in [Mode::Auto, Mode::Light, Mode::Plugged, Mode::Full] {
            for network in [Network::Unknown, Network::Metered, Network::Unmetered] {
                let device = Arc::new(DeviceMonitor::new(true));
                let controller = Controller::with_device(
                    Config { mode, network },
                    Power::External,
                    device.clone(),
                );
                assert!(controller.request().is_err());
                for conditions in blocked {
                    device.observe(conditions);
                    assert_eq!(controller.status().limits.connections, 0);
                    assert!(controller.request().is_err());
                    assert!(controller.reserve(1, &mut 0).is_err());
                    assert!(!controller.allows(0));
                }
                device.observe(good);
                assert_eq!(controller.status().limits.connections, 2);
                controller.request().unwrap();
                let mut used = 0;
                controller.reserve(1024, &mut used).unwrap();
                device.observe(blocked[0]);
                assert!(!controller.allows(used));
                device.observe(good);
                assert!(controller.allows(used));
                assert!(controller.status().remaining_burst_bytes < 64 * MIB);
                controller.configure(Config {
                    mode: Mode::Off,
                    network,
                });
                assert!(!controller.allows(0));
            }
        }
    }
    #[test]
    fn plugged_requires_confirmed_external_power_and_keeps_the_light_budget() {
        let config = Config {
            mode: Mode::Plugged,
            network: Network::Unmetered,
        };
        let controller = Controller::new(config, Power::Unknown);
        assert!(controller.status().paused_reason.is_some());
        assert!(controller.request().is_err());
        assert!(controller.reserve(1, &mut 0).is_err());
        controller.power(Power::External);
        assert_eq!(controller.status().limits.connections, 2);
        assert!(controller.status().paused_reason.is_none());
        controller.request().unwrap();
        controller.reserve(8 * MIB, &mut 0).unwrap();
        controller.power(Power::Battery);
        assert!(!controller.allows(8 * MIB));
        assert_eq!(controller.status().limits.connections, 0);
        controller.power(Power::External);
        assert!(controller.reserve(MIB, &mut 0).is_err());
        controller.configure(Config::default());
        assert!(controller.allows(0));
    }

    #[test]
    fn plugged_respects_background_caps_and_freezes_credit_on_battery() {
        let device = Arc::new(DeviceMonitor::new(false));
        let controller = Controller::with_device(
            Config {
                mode: Mode::Plugged,
                network: Network::Unmetered,
            },
            Power::External,
            device.clone(),
        );
        device.configure_background(BackgroundConfig {
            upload: BackgroundUpload::Minimal,
            connections: BackgroundConnections::One,
            ..BackgroundConfig::default()
        });
        device.set_backgrounded(true);
        assert_eq!(controller.status().limits.connections, 1);
        assert_eq!(controller.status().limits.bytes_per_minute, MIB / 4);
        controller.reserve(MIB, &mut 0).unwrap();
        controller.power(Power::Battery);
        assert_eq!(controller.status().limits.connections, 0);
        {
            let mut state = controller.0.lock().unwrap();
            let balance = state.bytes;
            let later = state.updated + std::time::Duration::from_secs(600);
            Controller::update(&mut state, later);
            assert_eq!(state.bytes, balance);
            state.updated = Instant::now();
        }
        device.set_backgrounded(false);
        assert!(!controller.allows(0));
        controller.power(Power::External);
        assert!(controller.reserve(MIB, &mut 0).is_err());
        assert_eq!(controller.status().limits.connections, 2);
    }

    #[test]
    fn auto_requires_external_power_and_explicit_unmetered_network() {
        let auto = Config::default();
        assert_eq!(auto.limits(Power::External).connections, 2);
        let unmetered = Config {
            network: Network::Unmetered,
            ..auto
        };
        assert_eq!(unmetered.limits(Power::External).connections, 16);
        assert_eq!(unmetered.limits(Power::Battery).connections, 2);
        assert_eq!(unmetered.limits(Power::Unknown).connections, 2);
        assert_eq!(
            parse_macos_power("Now drawing from 'AC Power'\nBattery 95%; charging"),
            Power::External
        );
        assert_eq!(
            parse_macos_power("Now drawing from 'Battery Power'"),
            Power::Battery
        );
        assert_eq!(parse_macos_power("error"), Power::Unknown);
    }
    #[test]
    fn aggregate_budget_survives_reconnect_and_power_changes() {
        let config = Config {
            mode: Mode::Auto,
            network: Network::Unmetered,
        };
        let controller = Controller::new(config, Power::External);
        let mut session = 0;
        controller.reserve(100 * MIB, &mut session).unwrap();
        controller.power(Power::Battery);
        assert!(!controller.allows(session));
        assert_eq!(controller.status().limits.connections, 2);
        controller.reserve(8 * MIB, &mut 0).unwrap();
        assert!(controller.reserve(MIB, &mut 0).is_err());
        controller.power(Power::External);
        assert!(controller.reserve(MIB, &mut 0).is_err()); // switching cannot refill budget
        controller.configure(Config {
            mode: Mode::Off,
            ..config
        });
        assert!(!controller.allows(0));
        assert!(controller.request().is_err());
    }
    #[test]
    fn refill_and_request_budget_are_bounded() {
        let controller = Controller::new(Config::default(), Power::Unknown);
        for _ in 0..60 {
            controller.request().unwrap();
        }
        assert!(controller.request().is_err());
        controller.reserve(8 * MIB, &mut 0).unwrap();
        let mut state = controller.0.lock().unwrap();
        let future = state.updated + std::time::Duration::from_secs(6000);
        Controller::update(&mut state, future);
        assert_eq!(state.bytes, (8 * MIB) as f64);
        assert_eq!(state.requests, 60.);
    }
}
