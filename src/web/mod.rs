pub mod dns;
pub mod html;

use std::sync::Arc;
use esp_idf_svc::http::server::{Configuration, EspHttpServer};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write;
use log::*;
use serde_json::json;

use crate::services::config_store::StationConfig;
use crate::wifi::WifiManager;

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
        server.fn_handler("/", Method::Get, |req| -> anyhow::Result<()> {
            let mut resp = req.into_ok_response()?;
            resp.write_all(html::INDEX_HTML.as_bytes())?;
            Ok(())
        })?;

        // 2. Wi-Fi Scan API: /api/scan
        let wifi_scan = wifi_mgr.clone();
        server.fn_handler("/api/scan", Method::Get, move |req| -> anyhow::Result<()> {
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
        server.fn_handler("/api/status", Method::Get, move |req| -> anyhow::Result<()> {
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
        })?;

        // 4. Configuration Submission API: /api/config
        let wifi_connect = wifi_mgr.clone();
        let cfg_save_store = config_store.clone();
        server.fn_handler("/api/config", Method::Post, move |mut req| -> anyhow::Result<()> {
            let mut body = Vec::new();
            let mut buf = [0u8; 256];
            loop {
                let n = req.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..n]);
                if body.len() > 2048 {
                    break; // Protect against oversized payloads
                }
            }

            match serde_json::from_slice::<StationConfig>(&body) {
                Ok(mut new_cfg) => {
                    // Preserve existing backend API key if submitted blank
                    if new_cfg
                        .backend_api_key
                        .as_deref()
                        .map(|s| s.trim().is_empty())
                        .unwrap_or(true)
                    {
                        if let Some(prev) = cfg_save_store.lock().unwrap().load() {
                            new_cfg.backend_api_key = prev.backend_api_key;
                        }
                    }
                    info!("Received valid StationConfig payload from web client");
                    match wifi_connect.connect_new_credentials(&new_cfg) {
                        Ok(ip) => {
                            let resp_body = json!({
                                "status": "ok",
                                "ip": ip,
                            });
                            let json_bytes = serde_json::to_vec(&resp_body)?;
                            let mut resp = req.into_response(
                                200,
                                Some("OK"),
                                &[("Content-Type", "application/json")],
                            )?;
                            resp.write_all(&json_bytes)?;
                        }
                        Err(err_msg) => {
                            warn!("Failed to connect with submitted credentials: {}", err_msg);
                            let resp_body = json!({
                                "status": "error",
                                "message": err_msg,
                            });
                            let json_bytes = serde_json::to_vec(&resp_body)?;
                            let mut resp = req.into_response(
                                400,
                                Some("Bad Request"),
                                &[("Content-Type", "application/json")],
                            )?;
                            resp.write_all(&json_bytes)?;
                        }
                    }
                }
                Err(e) => {
                    warn!("Invalid JSON received in /api/config: {:?}", e);
                    let resp_body = json!({
                        "status": "error",
                        "message": format!("Invalid JSON format: {:?}", e),
                    });
                    let json_bytes = serde_json::to_vec(&resp_body)?;
                    let mut resp = req.into_response(
                        400,
                        Some("Invalid JSON"),
                        &[("Content-Type", "application/json")],
                    )?;
                    resp.write_all(&json_bytes)?;
                }
            }
            Ok(())
        })?;

        // 5. Captive Portal Detection Handlers
        let captive_redirect = |req: esp_idf_svc::http::server::Request<&mut esp_idf_svc::http::server::EspHttpConnection<'_>>| -> anyhow::Result<()> {
            let mut resp = req.into_response(
                302,
                Some("Found"),
                &[("Location", "http://192.168.71.1/")],
            )?;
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
