//! The HTTP API: JSON only, plus one static page.

use crate::shared::{now_ms, SharedState};
use crate::storage::StorageControl;
use crate::wifi::WifiControl;
use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write;
use log::info;
use sedno_core::api::{CtrlError, ImageSelection, WifiConfig};
use sedno_core::drives::DRIVE_COUNT;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::sync::Arc;

/// A file built into the firmware.
struct StaticFile {
    path: &'static str,
    content_type: &'static str,
    gzip: bool,
    body: &'static [u8],
}

const STATIC_FILES: &[StaticFile] = &[
    // web/src bundled into one page by web/build.mjs, run from build.rs.
    StaticFile {
        path: "/",
        content_type: "text/html; charset=utf-8",
        gzip: true,
        body: include_bytes!(concat!(env!("OUT_DIR"), "/index.html.gz")),
    },
    // The images the page loads by relative URL.
    StaticFile {
        path: "/bg.jpg",
        content_type: "image/jpeg",
        gzip: false,
        body: include_bytes!("../web/src/bg.jpg"),
    },
    StaticFile {
        path: "/logo.png",
        content_type: "image/png",
        gzip: false,
        body: include_bytes!("../web/src/logo.png"),
    },
];

/// The static files change only with the firmware, so the build identifies
/// them all: browsers revalidate on every load and get 304 until an update.
/// The version alone doesn't do: it stays the same across "-dirty" builds.
const ETAG: &str = concat!("\"", env!("SEDNO_VERSION"), "-", env!("SEDNO_BUILD_TIME"), "\"");
const MAX_BODY: usize = 512;
const JSON_HEADERS: &[(&str, &str)] = &[("Content-Type", "application/json")];

type Req<'a, 'b> = Request<&'a mut EspHttpConnection<'b>>;

fn reply(req: Req, code: u16, body: &[u8]) -> anyhow::Result<()> {
    let mut response = req.into_response(code, None, JSON_HEADERS)?;
    response.write_all(body)?;
    Ok(())
}

fn reply_json<T: Serialize>(req: Req, value: &T) -> anyhow::Result<()> {
    reply(req, 200, &serde_json::to_vec(value)?)
}

/// Replies with `{"error": <error>}`. `error` is a stable error code (`err_*`), not
/// user-facing text: the web UI translates it in `web/src/lib/api.js`, so a new or
/// renamed code needs a matching entry there.
fn reply_error(req: Req, code: u16, error: &str) -> anyhow::Result<()> {
    let body = serde_json::json!({ "error": error });
    reply(req, code, &serde_json::to_vec(&body)?)
}

fn reply_storage_error(req: Req, error: CtrlError) -> anyhow::Result<()> {
    let (code, error) = match error {
        CtrlError::NoCard => (503, "err_no_card"),
        CtrlError::BadName => (400, "err_bad_image_name"),
        CtrlError::NotFound => (404, "err_image_not_found"),
        CtrlError::BadImage => (422, "err_bad_image"),
        CtrlError::BadDrive => (404, "err_bad_drive"),
        CtrlError::InUse => (409, "err_image_in_use"),
        // Only the host's MOUNT by list index produces these.
        CtrlError::BadIndex | CtrlError::ListChanged => (500, "err_internal"),
        CtrlError::Io => (500, "err_card_io"),
        CtrlError::Timeout => (504, "err_storage_busy"),
    };
    reply_error(req, code, error)
}

/// The device is in WiFi Setup Mode, where disk emulation doesn't run.
fn reply_setup_mode(req: Req) -> anyhow::Result<()> {
    reply_error(req, 503, "err_setup_mode")
}

fn reply_not_setup_mode(req: Req) -> anyhow::Result<()> {
    reply_error(req, 409, "err_not_setup_mode")
}

fn read_json<T: DeserializeOwned>(req: &mut Req) -> Option<T> {
    let mut body = [0; MAX_BODY];
    let mut len = 0;
    while len < body.len() {
        match req.read(&mut body[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(_) => return None,
        }
    }
    serde_json::from_slice(&body[..len]).ok()
}

/// The drive number from `/api/drives/{n}`.
fn drive_number(req: &Req) -> Option<usize> {
    let number = req.uri().strip_prefix("/api/drives/")?;
    number.parse().ok().filter(|&n| n < DRIVE_COUNT)
}

type Server = EspHttpServer<'static>;

/// Requests that need disk emulation: refused in WiFi Setup Mode. Must match
/// what `emulation_handlers` registers.
const EMULATION_ONLY: &[(&str, Method)] = &[
    ("/api/images", Method::Get),
    ("/api/drives/*", Method::Put),
    ("/api/drives/*", Method::Delete),
    ("/api/reset", Method::Post),
];

/// Requests only for WiFi Setup Mode: refused outside it. Must match what
/// `setup_handlers` registers.
const SETUP_ONLY: &[(&str, Method)] = &[
    ("/api/wifi/scan", Method::Get),
    ("/api/wifi", Method::Put),
];

/// `storage` is `None` in WiFi Setup Mode. Each mode registers its own requests
/// and refuses the other mode's, so no handler checks the mode.
pub fn start(
    shared: Arc<SharedState>,
    storage: Option<StorageControl>,
    wifi: WifiControl,
) -> anyhow::Result<Server> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 10240,
        max_open_sockets: 4,
        lru_purge_enable: true,
        uri_match_wildcard: true,
        core: Some(esp_idf_svc::hal::cpu::Core::Core0),
        ..Default::default()
    })?;

    for file in STATIC_FILES {
        server.fn_handler(file.path, Method::Get, move |req| -> anyhow::Result<()> {
            let cached = req
                .header("If-None-Match")
                .is_some_and(|tags| tags.split(',').any(|tag| tag.trim() == ETAG));
            // "no-cache": keep it, but check with us before each use.
            let mut headers = vec![("ETag", ETAG), ("Cache-Control", "no-cache")];
            if cached {
                req.into_response(304, None, &headers)?;
                return Ok(());
            }
            headers.push(("Content-Type", file.content_type));
            if file.gzip {
                headers.push(("Content-Encoding", "gzip"));
            }
            req.into_response(200, None, &headers)?.write_all(file.body)?;
            Ok(())
        })?;
    }

    let wifi_status = shared.clone();
    server.fn_handler("/api/wifi", Method::Get, move |req| -> anyhow::Result<()> {
        let status = wifi_status.status.lock().unwrap().wifi.clone();
        reply_json(req, &status)
    })?;

    server.fn_handler(
        "/api/status",
        Method::Get,
        move |req| -> anyhow::Result<()> {
            let mut status = shared.status.lock().unwrap().clone();
            status.version = crate::build_info::VERSION;
            status.uptime_ms = now_ms();
            reply_json(req, &status)
        },
    )?;

    match storage {
        Some(storage) => {
            emulation_handlers(&mut server, storage)?;
            reject(&mut server, SETUP_ONLY, reply_not_setup_mode)?;
        }
        None => {
            setup_handlers(&mut server, wifi)?;
            reject(&mut server, EMULATION_ONLY, reply_setup_mode)?;
        }
    }

    info!("HTTP server started");
    Ok(server)
}

/// Registers `reply` for each of `requests`.
fn reject(
    server: &mut Server,
    requests: &[(&str, Method)],
    reply: fn(Req) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    for &(uri, method) in requests {
        server.fn_handler(uri, method, reply)?;
    }
    Ok(())
}

/// The requests in `EMULATION_ONLY`.
fn emulation_handlers(server: &mut Server, storage: StorageControl) -> anyhow::Result<()> {
    let images = storage.clone();
    server.fn_handler(
        "/api/images",
        Method::Get,
        move |req| -> anyhow::Result<()> {
            match images.list() {
                Ok(list) => reply_json(req, &list),
                Err(e) => reply_storage_error(req, e),
            }
        },
    )?;

    let select = storage.clone();
    server.fn_handler(
        "/api/drives/*",
        Method::Put,
        move |mut req| -> anyhow::Result<()> {
            let Some(drive) = drive_number(&req) else {
                return reply_storage_error(req, CtrlError::BadDrive);
            };
            let Some(selection) = read_json::<ImageSelection>(&mut req) else {
                return reply_error(req, 400, "err_bad_request");
            };
            match select.mount(drive, selection) {
                Ok(()) => reply(req, 200, b"{}"),
                Err(e) => reply_storage_error(req, e),
            }
        },
    )?;

    server.fn_handler(
        "/api/drives/*",
        Method::Delete,
        move |req| -> anyhow::Result<()> {
            let Some(drive) = drive_number(&req) else {
                return reply_storage_error(req, CtrlError::BadDrive);
            };
            match storage.eject(drive) {
                Ok(()) => reply(req, 200, b"{}"),
                Err(e) => reply_storage_error(req, e),
            }
        },
    )?;

    server.fn_handler(
        "/api/reset",
        Method::Post,
        move |req| -> anyhow::Result<()> {
            info!("Host reset from the web interface");
            crate::link::reset_host();
            reply(req, 200, b"{}")
        },
    )?;
    Ok(())
}

/// The requests in `SETUP_ONLY`.
fn setup_handlers(server: &mut Server, wifi: WifiControl) -> anyhow::Result<()> {
    let scan = wifi.clone();
    server.fn_handler(
        "/api/wifi/scan",
        Method::Get,
        move |req| -> anyhow::Result<()> {
            match scan.scan() {
                Some(networks) => reply_json(req, &networks),
                None => reply_error(req, 504, "err_scan_timeout"),
            }
        },
    )?;

    server.fn_handler(
        "/api/wifi",
        Method::Put,
        move |mut req| -> anyhow::Result<()> {
            let config = read_json::<WifiConfig>(&mut req).filter(WifiConfig::is_valid);
            let Some(config) = config else {
                return reply_error(req, 400, "err_bad_wifi_settings");
            };
            // On success the device restarts once this response is out.
            if wifi.save(config) {
                reply(req, 200, b"{}")
            } else {
                reply_error(req, 500, "err_wifi_save")
            }
        },
    )?;
    Ok(())
}
