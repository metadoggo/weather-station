use std::time::Duration;
use esp_idf_svc::http::client::{Configuration as HttpConfig, EspHttpConnection};
use embedded_svc::http::client::Client;
use embedded_svc::http::Method;
use log::*;

pub fn http_get(url: &str) -> anyhow::Result<String> {
    info!("Fetching URL: {}", url);
    let config = HttpConfig {
        timeout: Some(Duration::from_secs(15)),
        buffer_size: Some(4096),
        buffer_size_tx: Some(1024),
        use_global_ca_store: false,
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        ..Default::default()
    };

    let connection = EspHttpConnection::new(&config)?;
    let mut client = Client::wrap(connection);

    let headers = [
        ("User-Agent", "ESP32C6-WeatherStation/1.0"),
        ("Accept", "application/json"),
    ];

    let request = client.request(Method::Get, url, &headers)?;
    let mut response = request.submit()?;

    let status = response.status();
    info!("HTTP response status: {}", status);
    if status < 200 || status >= 300 {
        anyhow::bail!("HTTP GET {} failed with status {}", url, status);
    }

    // Pre-allocate to reduce heap fragmentation from vector reallocation
    let mut body = Vec::with_capacity(4096);
    let mut buf = [0u8; 1024];
    loop {
        match response.read(&mut buf) {
            Ok(0) => break, // EOF reached
            Ok(n) => {
                body.extend_from_slice(&buf[..n]);
            }
            Err(e) => {
                warn!("HTTP read stream error: {:?}", e);
                break;
            }
        }
    }

    let body_str = String::from_utf8(body)?;
    info!(
        "HTTP GET complete ({} bytes). Preview: {:?}",
        body_str.len(),
        &body_str[..body_str.len().min(80)]
    );
    Ok(body_str)
}
