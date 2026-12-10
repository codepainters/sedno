//! The WiFi manager task. Runs the saved mode (access point or client), or the
//! fixed setup access point in WiFi Setup Mode. With WiFi off it isn't started.

use crate::setup;
use crate::shared::{now_ms, SharedState};
use crate::task::{self, Task};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::ipv4::{self, Ipv4Addr};
use esp_idf_svc::netif::{EspNetif, NetifConfiguration, NetifStack};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, ClientConfiguration, Configuration, EspWifi, WifiDriver,
};
use log::{info, warn};
use sedno_core::api::{WifiConfig, WifiCredentials, WifiNetwork, WifiStatus};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

const TASK: Task = Task {
    name: c"wifi",
    stack_size: 8192,
    priority: 5,
    core: Core::Core0,
};

/// Password for the AP during setup. WPA2: 8 to 63 characters.
const SETUP_PASSWORD: &str = "sedno-setup";
const _: () = assert!(
    SETUP_PASSWORD.len() >= 8 && SETUP_PASSWORD.len() <= 63,
    "WPA2 needs an 8 to 63 character password"
);

/// The device's address in access point mode (and WiFi Setup Mode); the README and
/// the setup page (web/src/components/Setup.svelte) give it to users. Set explicitly:
/// esp-idf-svc's default is 192.168.71.1, not ESP-IDF's usual 192.168.4.1.
const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 4, 1);
const NVS_NAMESPACE: &str = "wifi";
const NVS_KEY: &str = "config";
/// Room for the longest SSID and password even when JSON escapes every byte.
const NVS_VALUE_MAX: usize = 640;

const TICK: Duration = Duration::from_secs(1);
const CONNECT_RETRY_MS: u64 = 5000;
const SCAN_REPLY_TIMEOUT: Duration = Duration::from_secs(15);
const SAVE_REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// Lets the HTTP response to a save get out before the reboot.
const RESTART_DELAY: Duration = Duration::from_secs(1);

enum Command {
    Scan(Sender<Vec<WifiNetwork>>),
    Save(WifiConfig, Sender<bool>),
}

/// Handle for other tasks.
#[derive(Clone)]
pub struct WifiControl {
    commands: Sender<Command>,
}

impl WifiControl {
    pub fn scan(&self) -> Option<Vec<WifiNetwork>> {
        let (reply, rx) = mpsc::channel();
        self.commands.send(Command::Scan(reply)).ok()?;
        rx.recv_timeout(SCAN_REPLY_TIMEOUT).ok()
    }

    /// Saves the configuration; on success the device restarts shortly after.
    pub fn save(&self, config: WifiConfig) -> bool {
        let (reply, rx) = mpsc::channel();
        if self.commands.send(Command::Save(config, reply)).is_err() {
            return false;
        }
        rx.recv_timeout(SAVE_REPLY_TIMEOUT).unwrap_or(false)
    }
}

/// Returns `None` when WiFi is off outside setup mode: the modem stays unused.
pub fn start(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    shared: Arc<SharedState>,
    setup: bool,
) -> anyhow::Result<Option<WifiControl>> {
    let store = EspNvs::new(nvs.clone(), NVS_NAMESPACE, true)?;
    let config = load(&store);
    if config == WifiConfig::Off && !setup {
        info!("WiFi off");
        shared.status.lock().unwrap().wifi = WifiStatus::default();
        return Ok(None);
    }
    // What EspWifi::new does, but with our own access point address.
    let driver = WifiDriver::new(modem, sysloop, Some(nvs))?;
    let ap_netif = EspNetif::new_with_conf(&NetifConfiguration {
        ip_configuration: Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
            subnet: ipv4::Subnet {
                gateway: AP_IP,
                mask: ipv4::Mask(24),
            },
            ..Default::default()
        })),
        ..NetifConfiguration::wifi_default_router()
    })?;
    let wifi = EspWifi::wrap_all(driver, EspNetif::new(NetifStack::Sta)?, ap_netif)?;
    let mac = wifi.ap_netif().get_mac()?;
    let manager = Manager {
        wifi,
        store,
        shared,
        setup,
        setup_ssid: format!("Sedno-{:02X}{:02X}", mac[4], mac[5]),
        config,
        last_connect: 0,
    };
    let (tx, rx) = mpsc::channel();
    task::spawn(&TASK, move || manager.run(rx))?;
    Ok(Some(WifiControl { commands: tx }))
}

fn load(store: &EspNvs<NvsDefault>) -> WifiConfig {
    let mut buf = [0; NVS_VALUE_MAX];
    let saved = store.get_str(NVS_KEY, &mut buf).ok().flatten();
    saved
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default()
}

struct Manager {
    wifi: EspWifi<'static>,
    store: EspNvs<NvsDefault>,
    shared: Arc<SharedState>,
    setup: bool,
    setup_ssid: String,
    /// The saved configuration; in setup mode it's only reported, not run.
    config: WifiConfig,
    last_connect: u64,
}

impl Manager {
    fn run(mut self, commands: Receiver<Command>) -> ! {
        if let Err(e) = self.start() {
            warn!("WiFi start failed: {e}");
        }
        loop {
            self.publish_state();
            match commands.recv_timeout(TICK) {
                Ok(Command::Scan(reply)) => {
                    let _ = reply.send(self.scan());
                }
                Ok(Command::Save(config, reply)) => {
                    let saved = self.save(&config);
                    let _ = reply.send(saved);
                    if saved {
                        info!("WiFi settings saved, restarting");
                        std::thread::sleep(RESTART_DELAY);
                        setup::restart();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                // Outside setup mode no handle is kept (only setup mode's handlers hold
                // one), and recv_timeout then returns at once: tick by sleeping instead.
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(TICK),
            }
            self.keep_connected();
        }
    }

    fn save(&mut self, config: &WifiConfig) -> bool {
        let saved = serde_json::to_string(config)
            .ok()
            .is_some_and(|json| self.store.set_str(NVS_KEY, &json).is_ok());
        if !saved {
            warn!("Can't save WiFi settings");
        }
        saved
    }

    fn start(&mut self) -> Result<(), esp_idf_svc::sys::EspError> {
        let config = if self.setup {
            // Scanning needs the station interface next to the access point.
            let ap = ap_config(&self.setup_ssid, SETUP_PASSWORD);
            info!("WiFi Setup Mode, access point {}", self.setup_ssid);
            Configuration::Mixed(ClientConfiguration::default(), ap)
        } else {
            match &self.config {
                WifiConfig::Off => return Ok(()),
                WifiConfig::AccessPoint(c) => {
                    info!("WiFi access point {}", c.ssid);
                    Configuration::AccessPoint(ap_config(&c.ssid, &c.password))
                }
                WifiConfig::Client(c) => {
                    info!("WiFi client of {}", c.ssid);
                    Configuration::Client(client_config(c))
                }
            }
        };
        self.wifi.set_configuration(&config)?;
        self.wifi.start()?;
        if self.is_client() {
            self.connect();
        }
        Ok(())
    }

    fn is_client(&self) -> bool {
        !self.setup && matches!(self.config, WifiConfig::Client(_))
    }

    fn connect(&mut self) {
        self.last_connect = now_ms();
        if let Err(e) = self.wifi.connect() {
            warn!("WiFi connect failed: {e}");
        }
    }

    fn is_connected(&self) -> bool {
        self.wifi.is_connected().unwrap_or(false) && self.wifi.is_up().unwrap_or(false)
    }

    /// Client mode retries for as long as it takes: the button is the way out.
    fn keep_connected(&mut self) {
        if self.is_client()
            && !self.is_connected()
            && now_ms() - self.last_connect >= CONNECT_RETRY_MS
        {
            self.connect();
        }
    }

    /// Only offered in setup mode, where no connection attempts run.
    fn scan(&mut self) -> Vec<WifiNetwork> {
        match self.wifi.scan() {
            Ok(found) => found
                .into_iter()
                .map(|ap| WifiNetwork {
                    ssid: ap.ssid.to_string(),
                    rssi: ap.signal_strength,
                    open: matches!(ap.auth_method, None | Some(AuthMethod::None)),
                })
                .collect(),
            Err(e) => {
                warn!("WiFi scan failed: {e}");
                Vec::new()
            }
        }
    }

    fn publish_state(&self) {
        let connected = self.is_client() && self.is_connected();
        let ip = connected
            .then(|| self.wifi.sta_netif().get_ip_info().ok())
            .flatten()
            .map(|info| info.ip.to_string());
        let wifi = WifiStatus {
            setup: self.setup,
            mode: self.config.mode(),
            ssid: self.config.credentials().map(|c| c.ssid.clone()),
            connected,
            ip,
        };
        self.shared.status.lock().unwrap().wifi = wifi;
    }
}

fn auth_method(password: &str) -> AuthMethod {
    if password.is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    }
}

fn client_config(c: &WifiCredentials) -> ClientConfiguration {
    ClientConfiguration {
        ssid: c.ssid.as_str().try_into().unwrap_or_default(),
        password: c.password.as_str().try_into().unwrap_or_default(),
        auth_method: auth_method(&c.password),
        ..Default::default()
    }
}

fn ap_config(ssid: &str, password: &str) -> AccessPointConfiguration {
    AccessPointConfiguration {
        ssid: ssid.try_into().unwrap_or_default(),
        password: password.try_into().unwrap_or_default(),
        auth_method: auth_method(password),
        ..Default::default()
    }
}
