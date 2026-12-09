//! JSON types of the HTTP API, and validation of what comes in through it.

use crate::drives::DRIVE_COUNT;
use serde::{Deserialize, Serialize};

const MAX_IMAGE_NAME: usize = 255;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DriveStatus {
    pub image: Option<String>,
    /// From the image's metadata file.
    pub description: Option<String>,
    pub read_only: bool,
    pub last_track: Option<u8>,
    pub last_access_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CardState {
    #[default]
    NoCard,
    Mounting,
    Ready,
    Fault,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WifiMode {
    #[default]
    Off,
    AccessPoint,
    Client,
}

/// Never contains a password.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WifiStatus {
    /// The device is in WiFi Setup Mode, serving the setup access point.
    pub setup: bool,
    /// The saved mode.
    pub mode: WifiMode,
    /// The saved network, or the name of the saved access point.
    pub ssid: Option<String>,
    /// Client mode only.
    pub connected: bool,
    pub ip: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    pub version: &'static str,
    pub uptime_ms: u64,
    pub card: CardState,
    pub drives: [DriveStatus; DRIVE_COUNT],
    pub wifi: WifiStatus,
}

/// Why a request to the storage task failed, from the web or from the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CtrlError {
    NoCard,
    BadName,
    NotFound,
    /// Not a valid image of its format.
    BadImage,
    BadDrive,
    InUse,
    /// A list index past the end.
    BadIndex,
    /// The list an index came from is gone: the card was reinserted.
    ListChanged,
    Io,
    Timeout,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImageEntry {
    pub name: String,
    pub size: u64,
    /// From the image's metadata file.
    pub description: Option<String>,
}

/// A slice of the image list, for the host's LIST command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImagePage {
    /// Changes whenever the list is rebuilt, so an index can be checked against
    /// the list it came from.
    pub list_id: u8,
    pub total: u16,
    pub images: Vec<ImageEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImageList {
    pub images: Vec<ImageEntry>,
    pub truncated: bool,
}

/// A saved or requested drive's image assignment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSelection {
    pub image: String,
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WifiCredentials {
    pub ssid: String,
    #[serde(default)]
    pub password: String,
}

impl WifiCredentials {
    /// An empty password means an open network.
    pub fn is_valid(&self) -> bool {
        (1..=32).contains(&self.ssid.len())
            && (self.password.is_empty() || (8..=63).contains(&self.password.len()))
    }
}

/// The saved WiFi configuration, also the body of `PUT /api/wifi`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum WifiConfig {
    /// The default after flashing.
    #[default]
    Off,
    AccessPoint(WifiCredentials),
    Client(WifiCredentials),
}

impl WifiConfig {
    pub fn is_valid(&self) -> bool {
        self.credentials().is_none_or(WifiCredentials::is_valid)
    }

    pub fn mode(&self) -> WifiMode {
        match self {
            WifiConfig::Off => WifiMode::Off,
            WifiConfig::AccessPoint(_) => WifiMode::AccessPoint,
            WifiConfig::Client(_) => WifiMode::Client,
        }
    }

    pub fn credentials(&self) -> Option<&WifiCredentials> {
        match self {
            WifiConfig::Off => None,
            WifiConfig::AccessPoint(c) | WifiConfig::Client(c) => Some(c),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WifiNetwork {
    pub ssid: String,
    pub rssi: i8,
    pub open: bool,
}

/// Images live flat in one directory, so a name can't contain a path.
pub fn is_valid_image_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IMAGE_NAME
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
        && name != "."
        && name != ".."
        && !name.contains("..")
        && is_image_file(name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    /// `.img`: sector bytes only.
    Raw,
    /// `.dsk`: Extended DSK.
    Dsk,
}

const RAW_EXTENSION: &str = ".img";
const DSK_EXTENSION: &str = ".dsk";

/// The format an image file name stands for, by its extension.
pub fn image_format(name: &str) -> Option<ImageFormat> {
    let stem_end = name.len().checked_sub(4).filter(|&i| i > 0)?;
    if !name.is_char_boundary(stem_end) {
        return None;
    }
    let extension = &name[stem_end..];
    if extension.eq_ignore_ascii_case(RAW_EXTENSION) {
        Some(ImageFormat::Raw)
    } else if extension.eq_ignore_ascii_case(DSK_EXTENSION) {
        Some(ImageFormat::Dsk)
    } else {
        None
    }
}

pub fn is_image_file(name: &str) -> bool {
    image_format(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_names() {
        for good in [
            "a.img",
            "CP M 2.2.IMG",
            "żółw.img",
            "a.dsk",
            "B.DSK",
            "ż.Dsk",
        ] {
            assert!(is_valid_image_name(good), "{good}");
        }
        for bad in [
            "", ".img", ".dsk", "a.txt", "a.dskx", "../a.img", "x/a.img", "x\\a.img", "..a.img",
            "a\n.img", "../a.dsk",
        ] {
            assert!(!is_valid_image_name(bad), "{bad}");
        }
    }

    #[test]
    fn image_formats() {
        assert_eq!(image_format("a.img"), Some(ImageFormat::Raw));
        assert_eq!(image_format("A.IMG"), Some(ImageFormat::Raw));
        assert_eq!(image_format("a.dsk"), Some(ImageFormat::Dsk));
        assert_eq!(image_format("A.Dsk"), Some(ImageFormat::Dsk));
        for other in ["", "a", ".dsk", "a.txt", "aimg", "żdsk"] {
            assert_eq!(image_format(other), None, "{other}");
        }
    }

    #[test]
    fn wifi_credentials() {
        let creds = |ssid: &str, password: &str| WifiCredentials {
            ssid: ssid.into(),
            password: password.into(),
        };
        assert!(creds("net", "").is_valid());
        assert!(creds("net", "12345678").is_valid());
        assert!(!creds("", "12345678").is_valid());
        assert!(!creds("net", "short").is_valid());
        assert!(!creds(&"x".repeat(33), "").is_valid());
    }

    #[test]
    fn wifi_config_json() {
        let parse = |json: &str| serde_json::from_str::<WifiConfig>(json).unwrap();
        let creds = WifiCredentials {
            ssid: "net".into(),
            password: "12345678".into(),
        };
        let cases = [
            (WifiConfig::Off, r#"{"mode":"off"}"#),
            (
                WifiConfig::AccessPoint(creds.clone()),
                r#"{"mode":"access_point","ssid":"net","password":"12345678"}"#,
            ),
            (
                WifiConfig::Client(creds),
                r#"{"mode":"client","ssid":"net","password":"12345678"}"#,
            ),
        ];
        for (config, json) in cases {
            assert_eq!(serde_json::to_string(&config).unwrap(), json);
            assert_eq!(parse(json), config);
        }
        let open = parse(r#"{"mode":"client","ssid":"net"}"#);
        assert_eq!(open.credentials().unwrap().password, "");
        assert!(serde_json::from_str::<WifiConfig>(r#"{"mode":"station"}"#).is_err());
        assert!(serde_json::from_str::<WifiConfig>(r#"{"ssid":"net"}"#).is_err());
    }

    #[test]
    fn wifi_config_validation() {
        let creds = |ssid: &str, password: &str| WifiCredentials {
            ssid: ssid.into(),
            password: password.into(),
        };
        assert!(WifiConfig::Off.is_valid());
        assert!(WifiConfig::AccessPoint(creds("sedno", "")).is_valid());
        assert!(!WifiConfig::AccessPoint(creds("sedno", "short")).is_valid());
        assert!(WifiConfig::Client(creds("net", "12345678")).is_valid());
        assert!(!WifiConfig::Client(creds("", "12345678")).is_valid());
        assert_eq!(WifiConfig::Off.mode(), WifiMode::Off);
        assert_eq!(WifiConfig::Client(creds("n", "")).mode(), WifiMode::Client);
    }

    #[test]
    fn wifi_status_has_no_password() {
        let status = WifiStatus {
            setup: false,
            mode: WifiMode::AccessPoint,
            ssid: Some("sedno".into()),
            connected: false,
            ip: None,
        };
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(
            json,
            r#"{"setup":false,"mode":"access_point","ssid":"sedno","connected":false,"ip":null}"#
        );
    }
}
