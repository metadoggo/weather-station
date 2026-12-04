pub mod dns;
pub mod html;

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write;
use log::*;
use serde::Deserialize;
use serde_json::json;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use crate::config::{AP_IP, AP_SSID};
use crate::services::config_store::StationConfig;
use crate::wifi::WifiManager;

/// Maximum accepted JSON request body (bytes).
const MAX_REQUEST_BODY: usize = 2048;

/// Message returned when a settings change arrives over the home network instead of the hotspot.
const HOTSPOT_ONLY_MSG: &str = "Settings can only be changed from the setup hotspot. Hold the BOOT button \
for 3 seconds to start it, join the Wi-Fi network shown on the display and open http://192.168.71.1/.";

/// Which end of the httpd session socket to read.
#[derive(Clone, Copy)]
enum SocketEnd {
    Local,
    Peer,
}

/// IPv4 address of one end of the connection that carried `req`, read from the httpd session
/// socket. The HTTP server listens on a dual-stack socket, so IPv4 peers show up as IPv4-mapped
/// IPv6 addresses.
fn socket_ipv4(req: &mut Request<&mut EspHttpConnection<'_>>, end: SocketEnd) -> Option<Ipv4Addr> {
    let raw = req.connection().handle();
    unsafe {
        let fd = esp_idf_sys::httpd_req_to_sockfd(raw);
        if fd < 0 {
            return None;
        }
        let mut addr = esp_idf_sys::sockaddr_storage::default();
        let mut len =
            core::mem::size_of::<esp_idf_sys::sockaddr_storage>() as esp_idf_sys::socklen_t;
        let addr_ptr = &mut addr as *mut _ as *mut esp_idf_sys::sockaddr;
        let rc = match end {
            SocketEnd::Local => esp_idf_sys::lwip_getsockname(fd, addr_ptr, &mut len),
            SocketEnd::Peer => esp_idf_sys::lwip_getpeername(fd, addr_ptr, &mut len),
        };
        if rc != 0 {
            return None;
        }
        match addr.ss_family as u32 {
            esp_idf_sys::AF_INET => {
                let sin = &*(&addr as *const _ as *const esp_idf_sys::sockaddr_in);
                Some(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)))
            }
            esp_idf_sys::AF_INET6 => {
                let sin6 = &*(&addr as *const _ as *const esp_idf_sys::sockaddr_in6);
                Ipv6Addr::from(sin6.sin6_addr.un.u8_addr).to_ipv4_mapped()
            }
            _ => None,
        }
    }
}

/// True when `ip` is in the SoftAP's /24 subnet (esp-idf's default AP netif is 192.168.71.1/24).
fn in_ap_subnet(ip: Ipv4Addr, ap_ip: Ipv4Addr) -> bool {
    ip.octets()[..3] == ap_ip.octets()[..3]
}

/// True when the request arrived on the SoftAP (setup hotspot) interface: the connection's local
/// address is the AP IP *and* the peer is a hotspot client in the AP subnet. The peer check is
/// needed because lwIP uses a weak host model in Mixed mode — a home-network host can route
/// packets for the AP IP to the STA interface and they are accepted — but it cannot complete a
/// TCP handshake from a spoofed AP-subnet source, since replies to that subnet leave via the AP.
fn is_setup_hotspot_request(
    req: &mut Request<&mut EspHttpConnection<'_>>,
    wifi: &WifiManager,
) -> bool {
    let Ok(ap_ip) = AP_IP.parse::<Ipv4Addr>() else {
        return false;
    };
    let Some(local) = socket_ipv4(req, SocketEnd::Local) else {
        return false;
    };
    let Some(peer) = socket_ipv4(req, SocketEnd::Peer) else {
        return false;
    };
    // Guard against a home network that overlaps the AP subnet: then the interfaces can't be
    // told apart by address, so refuse rather than trust a LAN peer.
    let sta_overlaps = wifi
        .status()
        .sta_ip
        .as_deref()
        .and_then(|s| s.parse::<Ipv4Addr>().ok())
        .is_some_and(|sta| in_ap_subnet(sta, ap_ip));
    local == ap_ip && peer != ap_ip && in_ap_subnet(peer, ap_ip) && !sta_overlaps
}

/// Answers 403 unless the request arrived over the setup hotspot. Returns `Ok(None)` when the
/// request was rejected, otherwise hands it back.
fn require_setup_hotspot<'r, 'c>(
    mut req: Request<&'r mut EspHttpConnection<'c>>,
    wifi: &WifiManager,
    label: &str,
) -> anyhow::Result<Option<Request<&'r mut EspHttpConnection<'c>>>> {
    if is_setup_hotspot_request(&mut req, wifi) {
        return Ok(Some(req));
    }
    warn!(
        "Rejected {} request: not received over the setup hotspot",
        label
    );
    send_json(
        req,
        403,
        "Forbidden",
        &json!({ "status": "error", "message": HOTSPOT_ONLY_MSG }),
    )?;
    Ok(None)
}

/// Strips an optional `:port` suffix from a Host header value.
fn host_without_port(host: &str) -> &str {
    let host = host.trim();
    match host.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => host,
    }
}

/// True when the request's Host header is one of this device's own IP addresses (SoftAP or STA).
/// Rejecting other hosts blocks DNS-rebinding attacks from arbitrary web pages; applied to every
/// `/api/*` endpoint (reads and writes).
fn is_own_host(host: Option<&str>, wifi: &WifiManager) -> bool {
    let Some(host) = host.map(host_without_port) else {
        return false;
    };
    if host == AP_IP {
        return true;
    }
    wifi.status().sta_ip.as_deref() == Some(host)
}

/// CSRF protection for state-changing endpoints: requires `Content-Type: application/json`
/// (cross-site forms/no-cors fetches can't send it without a CORS preflight, which this server
/// never approves), a Host that is this device's IP, and a same-origin `Origin` header if present.
fn check_same_origin_json(
    req: &Request<&mut EspHttpConnection<'_>>,
    wifi: &WifiManager,
) -> Result<(), (u16, &'static str, String)> {
    let content_type = req.header("Content-Type").unwrap_or("");
    let is_json = content_type
        .split(';')
        .next()
        .map(|t| t.trim().eq_ignore_ascii_case("application/json"))
        .unwrap_or(false);
    if !is_json {
        return Err((
            415,
            "Unsupported Media Type",
            "Content-Type must be application/json.".to_string(),
        ));
    }

    let host = req.header("Host");
    if !is_own_host(host, wifi) {
        return Err((
            403,
            "Forbidden",
            format!(
                "Open the setup page via the device IP address (e.g. http://{}/) to change settings.",
                AP_IP
            ),
        ));
    }

    if let Some(origin) = req.header("Origin") {
        let expected = format!("http://{}", host.unwrap_or("").trim());
        if !origin.trim().eq_ignore_ascii_case(&expected) {
            return Err((
                403,
                "Forbidden",
                "Cross-origin requests are not allowed.".to_string(),
            ));
        }
    }
    Ok(())
}

/// Legacy combined payload for `/api/config` (all sections at once).
#[derive(Deserialize)]
struct LegacyConfigUpdate {
    wifi_ssid: String,
    #[serde(default)]
    wifi_pass: String,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    timezone: Option<String>,
    #[serde(default)]
    backend_url: Option<String>,
    #[serde(default)]
    backend_api_key: Option<String>,
    #[serde(default)]
    station_id: Option<String>,
}

#[derive(Deserialize)]
struct WifiConfigUpdate {
    wifi_ssid: String,
    #[serde(default)]
    wifi_pass: String,
}

#[derive(Deserialize)]
struct LocationConfigUpdate {
    #[serde(default)]
    city: Option<String>,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lon: Option<f64>,
    #[serde(default)]
    timezone: Option<String>,
}

#[derive(Deserialize)]
struct BackendConfigUpdate {
    #[serde(default)]
    backend_url: Option<String>,
    #[serde(default)]
    backend_api_key: Option<String>,
    #[serde(default)]
    station_id: Option<String>,
}

/// Reads the request body; returns `None` if it exceeds `MAX_REQUEST_BODY`.
fn read_request_body(
    req: &mut Request<&mut EspHttpConnection<'_>>,
) -> anyhow::Result<Option<Vec<u8>>> {
    let mut body = Vec::new();
    let mut buf = [0u8; 256];
    loop {
        let n = req.read(&mut buf)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
        if body.len() > MAX_REQUEST_BODY {
            return Ok(None); // Protect against oversized payloads
        }
    }
    Ok(Some(body))
}

/// Rejects read-only API requests whose Host is not this device (DNS rebinding). Returns
/// `Ok(None)` when the request was answered with 403, otherwise hands the request back.
fn require_own_host<'r, 'c>(
    req: Request<&'r mut EspHttpConnection<'c>>,
    wifi: &WifiManager,
    label: &str,
) -> anyhow::Result<Option<Request<&'r mut EspHttpConnection<'c>>>> {
    if is_own_host(req.header("Host"), wifi) {
        return Ok(Some(req));
    }
    warn!("Rejected {} request: foreign Host header", label);
    send_json(
        req,
        403,
        "Forbidden",
        &json!({ "status": "error", "message": "Open the setup page via the device IP address." }),
    )?;
    Ok(None)
}

fn send_json<T: serde::Serialize>(
    req: Request<&mut EspHttpConnection<'_>>,
    status: u16,
    status_msg: &str,
    payload: &T,
) -> anyhow::Result<()> {
    let json_bytes = serde_json::to_vec(payload)?;
    let mut resp = req.into_response(
        status,
        Some(status_msg),
        &[
            ("Content-Type", "application/json"),
            ("Cache-Control", "no-cache"),
        ],
    )?;
    resp.write_all(&json_bytes)?;
    Ok(())
}

fn handle_json_post<T, F>(
    req: Request<&mut EspHttpConnection<'_>>,
    wifi: &WifiManager,
    label: &str,
    handler: F,
) -> anyhow::Result<()>
where
    T: serde::de::DeserializeOwned,
    F: FnOnce(T) -> Result<serde_json::Value, String>,
{
    // Settings may only be saved over the setup hotspot (never from the home network).
    let Some(mut req) = require_setup_hotspot(req, wifi, label)? else {
        return Ok(());
    };
    if let Err((code, reason, msg)) = check_same_origin_json(&req, wifi) {
        warn!("Rejected {} request: {}", label, msg);
        return send_json(
            req,
            code,
            reason,
            &json!({ "status": "error", "message": msg }),
        );
    }
    let Some(body) = read_request_body(&mut req)? else {
        return send_json(
            req,
            413,
            "Payload Too Large",
            &json!({ "status": "error", "message": "Request body too large." }),
        );
    };
    match serde_json::from_slice::<T>(&body) {
        Ok(payload) => match handler(payload) {
            Ok(resp_body) => {
                send_json(req, 200, "OK", &resp_body)?;
                // A successful save over the hotspot shortens a button-started setup window.
                wifi.note_setup_saved();
            }
            Err(err_msg) => {
                warn!("Failed to update {}: {}", label, err_msg);
                send_json(
                    req,
                    400,
                    "Bad Request",
                    &json!({ "status": "error", "message": err_msg }),
                )?;
            }
        },
        Err(e) => {
            warn!("Invalid JSON received in {}: {:?}", label, e);
            send_json(
                req,
                400,
                "Invalid JSON",
                &json!({ "status": "error", "message": format!("Invalid JSON format: {:?}", e) }),
            )?;
        }
    }
    Ok(())
}

pub struct WebServer {
    _server: EspHttpServer<'static>,
}

impl WebServer {
    pub fn start(wifi_mgr: Arc<WifiManager>) -> anyhow::Result<Self> {
        let config_store = wifi_mgr.config_store();
        let config = Configuration {
            stack_size: 10240,
            ..Default::default()
        };
        let mut server = EspHttpServer::new(&config)?;

        // 1. Root Setup Page
        let wifi_root = wifi_mgr.clone();
        server.fn_handler("/", Method::Get, move |req| -> anyhow::Result<()> {
            // Captive-portal clients may arrive with an arbitrary Host (DNS hijack); send them to
            // the AP IP so the page's same-origin API calls pass the Host check.
            if wifi_root.is_ap_active() && !is_own_host(req.header("Host"), &wifi_root) {
                let location = format!("http://{}/", AP_IP);
                let mut resp =
                    req.into_response(302, Some("Found"), &[("Location", location.as_str())])?;
                resp.write_all(b"Redirecting to setup...")?;
                return Ok(());
            }
            let mut resp = req.into_ok_response()?;
            resp.write_all(html::INDEX_HTML.as_bytes())?;
            Ok(())
        })?;

        // 2. Wi-Fi Scan API: /api/scan
        let wifi_scan = wifi_mgr.clone();
        server.fn_handler("/api/scan", Method::Get, move |req| -> anyhow::Result<()> {
            let Some(req) = require_own_host(req, &wifi_scan, "/api/scan")? else {
                return Ok(());
            };
            let Some(req) = require_setup_hotspot(req, &wifi_scan, "/api/scan")? else {
                return Ok(());
            };
            match wifi_scan.scan_networks() {
                Ok(networks) => {
                    let json_bytes = serde_json::to_vec(&networks)?;
                    let mut resp = req.into_response(
                        200,
                        Some("OK"),
                        &[
                            ("Content-Type", "application/json"),
                            ("Cache-Control", "no-cache"),
                        ],
                    )?;
                    resp.write_all(&json_bytes)?;
                }
                Err(e) => {
                    warn!("Wi-Fi scan failed: {:?}", e);
                    let err_json = json!({ "error": format!("{:?}", e) });
                    let json_bytes = serde_json::to_vec(&err_json)?;
                    let mut resp = req.into_response(
                        500,
                        Some("Scan Failed"),
                        &[("Content-Type", "application/json")],
                    )?;
                    resp.write_all(&json_bytes)?;
                }
            }
            Ok(())
        })?;

        // 3. Status API: /api/status
        let wifi_status = wifi_mgr.clone();
        let cfg_status = config_store.clone();
        server.fn_handler(
            "/api/status",
            Method::Get,
            move |req| -> anyhow::Result<()> {
                let Some(mut req) = require_own_host(req, &wifi_status, "/api/status")? else {
                    return Ok(());
                };
                // On the home network the page is read-only (no secrets are ever returned here).
                let can_edit = is_setup_hotspot_request(&mut req, &wifi_status);
                let st = wifi_status.status();
                let saved_cfg = cfg_status.lock().unwrap().load();

                let status_data = json!({
                    "connected": st.is_connected,
                    "ap_active": st.is_ap_active,
                    "ip": st.sta_ip,
                    "ssid": saved_cfg.as_ref().map(|c| c.wifi_ssid.clone()).or(st.configured_ssid),
                    "city": saved_cfg.as_ref().and_then(|c| c.city.clone()),
                    "lat": saved_cfg.as_ref().and_then(|c| c.lat),
                    "lon": saved_cfg.as_ref().and_then(|c| c.lon),
                    "timezone": saved_cfg.as_ref().and_then(|c| c.timezone.clone()),
                    "backend_url": saved_cfg.as_ref().and_then(|c| c.backend_url.clone()),
                    "station_id": saved_cfg.as_ref().and_then(|c| c.station_id.clone()),
                    "has_backend_api_key": saved_cfg
                        .as_ref()
                        .and_then(|c| c.backend_api_key.as_ref())
                        .map(|k| !k.is_empty())
                        .unwrap_or(false),
                    "last_backend_error": wifi_status.last_backend_error(),
                    "can_edit": can_edit,
                    "ap_ssid": AP_SSID,
                    "ap_ip": AP_IP,
                });

                let json_bytes = serde_json::to_vec(&status_data)?;
                let mut resp = req.into_response(
                    200,
                    Some("OK"),
                    &[
                        ("Content-Type", "application/json"),
                        ("Cache-Control", "no-cache"),
                    ],
                )?;
                resp.write_all(&json_bytes)?;
                Ok(())
            },
        )?;

        // 4. Configuration Submission API: /api/config (combined backwards-compatible endpoint)
        let wifi_connect = wifi_mgr.clone();
        server.fn_handler(
            "/api/config",
            Method::Post,
            move |req| -> anyhow::Result<()> {
                handle_json_post::<LegacyConfigUpdate, _>(req, &wifi_connect, "/api/config", |p| {
                    // Run the same validation as the per-section endpoints.
                    let mut new_cfg: StationConfig = wifi_connect.load_base_config(true)?;
                    new_cfg.apply_wifi(p.wifi_ssid, p.wifi_pass)?;
                    new_cfg.apply_location(p.city, p.lat, p.lon, p.timezone)?;
                    new_cfg.apply_backend(p.backend_url, p.backend_api_key, p.station_id)?;
                    info!("Received valid StationConfig payload from web client");
                    let ip = wifi_connect.connect_new_credentials(&new_cfg)?;
                    Ok(json!({ "status": "ok", "ip": ip }))
                })
            },
        )?;

        // 4a. Independent Wi-Fi Save API: /api/config/wifi
        let wifi_only = wifi_mgr.clone();
        server.fn_handler(
            "/api/config/wifi",
            Method::Post,
            move |req| -> anyhow::Result<()> {
                handle_json_post::<WifiConfigUpdate, _>(
                    req,
                    &wifi_only,
                    "/api/config/wifi",
                    |payload| {
                        let ip = wifi_only
                            .update_wifi_credentials(payload.wifi_ssid, payload.wifi_pass)?;
                        Ok(json!({ "status": "ok", "ip": ip }))
                    },
                )
            },
        )?;

        // 4b. Independent Location Save API: /api/config/location
        let wifi_loc = wifi_mgr.clone();
        server.fn_handler(
            "/api/config/location",
            Method::Post,
            move |req| -> anyhow::Result<()> {
                handle_json_post::<LocationConfigUpdate, _>(
                    req,
                    &wifi_loc,
                    "/api/config/location",
                    |payload| {
                        let loc = wifi_loc.update_location(
                            payload.city,
                            payload.lat,
                            payload.lon,
                            payload.timezone,
                        )?;
                        Ok(json!({
                            "status": "ok",
                            "city": loc.city,
                            "lat": loc.lat,
                            "lon": loc.lon,
                            "timezone": loc.timezone,
                        }))
                    },
                )
            },
        )?;

        // 4c. Independent Remote Backend Save API: /api/config/backend
        let wifi_backend = wifi_mgr.clone();
        server.fn_handler(
            "/api/config/backend",
            Method::Post,
            move |req| -> anyhow::Result<()> {
                handle_json_post::<BackendConfigUpdate, _>(
                    req,
                    &wifi_backend,
                    "/api/config/backend",
                    |payload| {
                        let backend = wifi_backend.update_backend(
                            payload.backend_url,
                            payload.backend_api_key,
                            payload.station_id,
                        )?;
                        Ok(json!({
                            "status": "ok",
                            "configured": backend.is_configured(),
                            "station_id": backend.station_id,
                            "has_backend_api_key": !backend.api_key.is_empty(),
                        }))
                    },
                )
            },
        )?;

        // 5. Captive Portal Detection Handlers
        let captive_redirect = |req: esp_idf_svc::http::server::Request<
            &mut esp_idf_svc::http::server::EspHttpConnection<'_>,
        >|
         -> anyhow::Result<()> {
            let mut resp =
                req.into_response(302, Some("Found"), &[("Location", "http://192.168.71.1/")])?;
            resp.write_all(b"Redirecting to setup...")?;
            Ok(())
        };

        server.fn_handler("/generate_204", Method::Get, captive_redirect)?;
        server.fn_handler("/hotspot-detect.html", Method::Get, captive_redirect)?;
        server.fn_handler("/ncsi.txt", Method::Get, captive_redirect)?;
        server.fn_handler("/connecttest.txt", Method::Get, captive_redirect)?;

        info!("Embedded HTTP WebServer successfully started on port 80");
        Ok(Self { _server: server })
    }
}
