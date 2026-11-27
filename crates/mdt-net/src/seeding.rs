//! Local serving budgets. They do not advertise availability or promise custody.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{sync::Mutex, time::Instant};

const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Auto,
    Off,
    Light,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    External,
    Battery,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub connections: usize,
    pub session_bytes: u64,
    pub burst_bytes: u64,
    pub bytes_per_minute: u64,
    pub requests_per_minute: u64,
}
impl Config {
    pub fn limits(self, power: Power) -> Limits {
        if self.mode == Mode::Off {
            return Limits {
                connections: 0,
                session_bytes: 0,
                burst_bytes: 0,
                bytes_per_minute: 0,
                requests_per_minute: 0,
            };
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
}
struct State {
    config: Config,
    power: Power,
    bytes: f64,
    requests: f64,
    updated: Instant,
}
pub(crate) struct Controller(Mutex<State>);
impl Controller {
    pub fn new(config: Config, power: Power) -> Self {
        let limits = config.limits(power);
        Self(Mutex::new(State {
            config,
            power,
            bytes: limits.burst_bytes as f64,
            requests: limits.requests_per_minute as f64,
            updated: Instant::now(),
        }))
    }
    fn update(state: &mut State, now: Instant) {
        let elapsed = now.duration_since(state.updated).as_secs_f64() / 60.;
        let limits = state.config.limits(state.power);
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
            power: state.power,
            limits: state.config.limits(state.power),
            remaining_burst_bytes: state.bytes as u64,
        }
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
            state.config.limits(state.power).connections > 0 && state.requests >= 1.,
            "Seeding request budget exhausted"
        );
        state.requests -= 1.;
        Ok(())
    }
    pub fn reserve(&self, bytes: u64, session_bytes: &mut u64) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        Self::update(&mut state, Instant::now());
        let limits = state.config.limits(state.power);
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
        let state = self.0.lock().unwrap();
        let limits = state.config.limits(state.power);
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
