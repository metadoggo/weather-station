use std::time::Duration;
use esp_idf_svc::http::client::{Configuration as HttpConfig, EspHttpConnection};
use embedded_svc::http::client::Client;
use embedded_svc::http::Headers;
use embedded_svc::http::Method;
use embedded_svc::io::Read;
use log::*;

pub fn sync_time_from_http_date(date_str: &str) {
    // RFC 2822 format: e.g. "Thu, 15 Oct 2026 17:48:24 GMT"
    let parts: Vec<&str> = date_str.split_whitespace().collect();
    if parts.len() < 5 {
        return;
    }
    let day: u32 = match parts[1].parse() {
        Ok(d) => d,
        Err(_) => return,
    };
    let month_str = parts[2].to_ascii_uppercase();
    let month: u32 = match month_str.as_str() {
        "JAN" => 1, "FEB" => 2, "MAR" => 3, "APR" => 4, "MAY" => 5, "JUN" => 6,
        "JUL" => 7, "AUG" => 8, "SEP" => 9, "OCT" => 10, "NOV" => 11, "DEC" => 12,
        _ => return,
    };
    let year: i32 = match parts[3].parse() {
        Ok(y) => y,
        Err(_) => return,
    };
    let time_parts: Vec<&str> = parts[4].split(':').collect();
    if time_parts.len() < 3 {
        return;
    }
    let hour: i64 = match time_parts[0].parse() {
        Ok(h) => h,
        Err(_) => return,
    };
    let min: i64 = match time_parts[1].parse() {
        Ok(m) => m,
        Err(_) => return,
    };
    let sec: i64 = match time_parts[2].parse() {
        Ok(s) => s,
        Err(_) => return,
    };

    // Calculate epoch seconds (Euclidean affine algorithm)
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era as i64 * 146097 + doe as i64 - 719468;
    let epoch_secs = days * 86400 + hour * 3600 + min * 60 + sec;

    if epoch_secs > 1700000000 {
        let tv = esp_idf_svc::sys::timeval {
            tv_sec: epoch_secs as _,
            tv_usec: 0,
        };
        unsafe {
            esp_idf_svc::sys::settimeofday(&tv, std::ptr::null());
        }
        info!(
            "Clock synchronized via HTTP Date header: {} -> Epoch: {}",
            date_str, epoch_secs
        );
    }
}

pub fn http_get(url: &str) -> anyhow::Result<String> {
    info!("Fetching URL: {}", url);
    let config = HttpConfig {
        timeout: Some(Duration::from_secs(15)),
        buffer_size: Some(4096),
        buffer_size_tx: Some(1024),
        use_global_ca_store: true,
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

    // Automatically sync clock from HTTP Date header if present
    if let Some(date_header) = response.header("Date") {
        sync_time_from_http_date(date_header);
    }

    let mut body = Vec::new();
    let mut buf = [0u8; 1024];
    let mut zero_reads = 0;
    loop {
        match response.read(&mut buf) {
            Ok(0) => {
                zero_reads += 1;
                // Wait briefly for trailing chunked packets if any are in flight
                if zero_reads >= 3 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Ok(n) => {
                zero_reads = 0;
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
