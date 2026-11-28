use log::*;

fn sync_system_time_from_http_date(date_str: &str) {
    let mut now_epoch: libc::time_t = 0;
    unsafe {
        libc::time(&mut now_epoch);
    }

    // Example date_str: "Wed, 21 Oct 2026 16:20:49 GMT"
    let parts: Vec<&str> = date_str.split_whitespace().collect();
    if parts.len() < 5 {
        return;
    }

    let day = match parts[1].parse::<i64>() {
        Ok(d) => d,
        Err(_) => return,
    };

    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = match months.iter().position(|&m| m.eq_ignore_ascii_case(parts[2])) {
        Some(idx) => (idx + 1) as i64,
        None => return,
    };

    let year = match parts[3].parse::<i64>() {
        Ok(y) => y,
        Err(_) => return,
    };

    let time_parts: Vec<&str> = parts[4].split(':').collect();
    if time_parts.len() < 3 {
        return;
    }
    let hour = match time_parts[0].parse::<i64>() {
        Ok(h) => h,
        Err(_) => return,
    };
    let min = match time_parts[1].parse::<i64>() {
        Ok(m) => m,
        Err(_) => return,
    };
    let sec = match time_parts[2].parse::<i64>() {
        Ok(s) => s,
        Err(_) => return,
    };

    // Howard Hinnant's civil day algorithm from year, month, day
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month <= 2 { month + 9 } else { month - 3 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let epoch_seconds = days * 86400 + hour * 3600 + min * 60 + sec;

    let diff = (now_epoch as i64 - epoch_seconds).abs();
    if diff > 5 {
        let tv = esp_idf_sys::timeval {
            tv_sec: epoch_seconds as _,
            tv_usec: 0,
        };
        unsafe {
            esp_idf_sys::settimeofday(&tv, core::ptr::null());
        }
        info!(
            "🕒 Authoritative time synchronized via HTTP Date header: '{}' (epoch: {})",
            date_str, epoch_seconds
        );
    }
}

struct HttpContext {
    body: Vec<u8>,
    error_msg: String,
}

unsafe extern "C" fn http_event_handler(
    evt: *mut esp_idf_sys::esp_http_client_event_t,
) -> esp_idf_sys::esp_err_t {
    let evt = &*evt;
    let ctx = (evt.user_data as *mut HttpContext).as_mut();

    match evt.event_id {
        esp_idf_sys::esp_http_client_event_id_t_HTTP_EVENT_ON_DATA => {
            if let Some(ctx) = ctx {
                if !evt.data.is_null() && evt.data_len > 0 {
                    let slice =
                        core::slice::from_raw_parts(evt.data as *const u8, evt.data_len as usize);
                    ctx.body.extend_from_slice(slice);
                }
            }
        }
        esp_idf_sys::esp_http_client_event_id_t_HTTP_EVENT_ON_HEADER => {
            if !evt.header_key.is_null() && !evt.header_value.is_null() {
                if let (Ok(key), Ok(val)) = (
                    core::ffi::CStr::from_ptr(evt.header_key).to_str(),
                    core::ffi::CStr::from_ptr(evt.header_value).to_str(),
                ) {
                    if key.eq_ignore_ascii_case("Date") {
                        sync_system_time_from_http_date(val);
                    }
                }
            }
        }
        esp_idf_sys::esp_http_client_event_id_t_HTTP_EVENT_ERROR => {
            if let Some(ctx) = ctx {
                let mut mbedtls_err: core::ffi::c_int = 0;
                let mut mbedtls_flags: core::ffi::c_int = 0;
                if !evt.data.is_null() {
                    let _ = unsafe {
                        esp_idf_sys::esp_tls_get_and_clear_last_error(
                            evt.data as _,
                            &mut mbedtls_err,
                            &mut mbedtls_flags,
                        )
                    };
                }
                if mbedtls_err != 0 || mbedtls_flags != 0 {
                    ctx.error_msg = format!(
                        "mbedtls err: -0x{:04x}, flags: 0x{:08x}",
                        -mbedtls_err, mbedtls_flags
                    );
                } else {
                    ctx.error_msg = "connection error during HTTP transfer".to_string();
                }
            }
        }
        _ => {}
    }
    esp_idf_sys::ESP_OK
}

pub fn http_get(url: &str) -> anyhow::Result<String> {
    info!("Fetching URL: {}", url);
    let c_url = std::ffi::CString::new(url)?;

    let mut ctx = HttpContext {
        body: Vec::with_capacity(4096),
        error_msg: String::new(),
    };

    let config = esp_idf_sys::esp_http_client_config_t {
        url: c_url.as_ptr(),
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        skip_cert_common_name_check: false, // Keep SNI enabled so server receives hostname
        timeout_ms: 15000,
        buffer_size: 4096,
        buffer_size_tx: 1024,
        event_handler: Some(http_event_handler),
        user_data: &mut ctx as *mut _ as *mut core::ffi::c_void,
        ..Default::default()
    };

    let client = unsafe { esp_idf_sys::esp_http_client_init(&config) };
    if client.is_null() {
        anyhow::bail!("Failed to initialize esp_http_client");
    }

    // Set User-Agent and Accept headers
    let ua = std::ffi::CString::new("ESP32C6-WeatherStation/1.0")?;
    let ua_hdr = std::ffi::CString::new("User-Agent")?;
    let acc = std::ffi::CString::new("application/json")?;
    let acc_hdr = std::ffi::CString::new("Accept")?;
    unsafe {
        esp_idf_sys::esp_http_client_set_header(client, ua_hdr.as_ptr(), ua.as_ptr());
        esp_idf_sys::esp_http_client_set_header(client, acc_hdr.as_ptr(), acc.as_ptr());
    }

    let err = unsafe { esp_idf_sys::esp_http_client_perform(client) };
    let status_code = unsafe { esp_idf_sys::esp_http_client_get_status_code(client) };
    let sock_errno = unsafe { esp_idf_sys::esp_http_client_get_errno(client) };
    info!("HTTP response status: {}", status_code);

    if err != esp_idf_sys::ESP_OK {
        let err_name = unsafe {
            core::ffi::CStr::from_ptr(esp_idf_sys::esp_err_to_name(err))
                .to_str()
                .unwrap_or("UNKNOWN")
        };
        unsafe {
            esp_idf_sys::esp_http_client_cleanup(client);
        }
        anyhow::bail!(
            "HTTP request to {} failed: {} (code {}), errno: {}, detail: {}",
            url,
            err_name,
            err,
            sock_errno,
            if ctx.error_msg.is_empty() {
                "none"
            } else {
                &ctx.error_msg
            }
        );
    }

    if status_code < 200 || status_code >= 300 {
        let body_preview = String::from_utf8_lossy(&ctx.body[..ctx.body.len().min(120)]).to_string();
        unsafe {
            esp_idf_sys::esp_http_client_cleanup(client);
        }
        anyhow::bail!(
            "HTTP GET {} failed with status {} (preview: {:?})",
            url,
            status_code,
            body_preview
        );
    }

    unsafe {
        esp_idf_sys::esp_http_client_cleanup(client);
    }

    let body_str = String::from_utf8(ctx.body)?;
    info!(
        "HTTP GET complete ({} bytes). Preview: {:?}",
        body_str.len(),
        &body_str[..body_str.len().min(80)]
    );
    Ok(body_str)
}

pub fn http_post_json(
    url: &str,
    bearer_token: Option<&str>,
    json_body: &str,
) -> anyhow::Result<String> {
    let c_url = std::ffi::CString::new(url)?;

    let mut ctx = HttpContext {
        body: Vec::with_capacity(1024),
        error_msg: String::new(),
    };

    let config = esp_idf_sys::esp_http_client_config_t {
        url: c_url.as_ptr(),
        method: esp_idf_sys::esp_http_client_method_t_HTTP_METHOD_POST,
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        skip_cert_common_name_check: false,
        timeout_ms: 15000,
        buffer_size: 2048,
        buffer_size_tx: 1024,
        event_handler: Some(http_event_handler),
        user_data: &mut ctx as *mut _ as *mut core::ffi::c_void,
        ..Default::default()
    };

    let client = unsafe { esp_idf_sys::esp_http_client_init(&config) };
    if client.is_null() {
        anyhow::bail!("Failed to initialize esp_http_client for POST");
    }

    let ua = std::ffi::CString::new("ESP32C6-WeatherStation/1.0")?;
    let ua_hdr = std::ffi::CString::new("User-Agent")?;
    let acc = std::ffi::CString::new("application/json")?;
    let acc_hdr = std::ffi::CString::new("Accept")?;
    let ct = std::ffi::CString::new("application/json")?;
    let ct_hdr = std::ffi::CString::new("Content-Type")?;
    unsafe {
        esp_idf_sys::esp_http_client_set_header(client, ua_hdr.as_ptr(), ua.as_ptr());
        esp_idf_sys::esp_http_client_set_header(client, acc_hdr.as_ptr(), acc.as_ptr());
        esp_idf_sys::esp_http_client_set_header(client, ct_hdr.as_ptr(), ct.as_ptr());
    }

    let auth_val_cstr;
    let auth_hdr_cstr;
    if let Some(tok) = bearer_token.filter(|t| !t.is_empty()) {
        auth_hdr_cstr = std::ffi::CString::new("Authorization")?;
        auth_val_cstr = std::ffi::CString::new(format!("Bearer {}", tok))?;
        unsafe {
            esp_idf_sys::esp_http_client_set_header(
                client,
                auth_hdr_cstr.as_ptr(),
                auth_val_cstr.as_ptr(),
            );
        }
    }

    unsafe {
        esp_idf_sys::esp_http_client_set_post_field(
            client,
            json_body.as_ptr() as *const core::ffi::c_char,
            json_body.len() as core::ffi::c_int,
        );
    }

    let err = unsafe { esp_idf_sys::esp_http_client_perform(client) };
    let status_code = unsafe { esp_idf_sys::esp_http_client_get_status_code(client) };

    if err != esp_idf_sys::ESP_OK {
        let err_name = unsafe {
            core::ffi::CStr::from_ptr(esp_idf_sys::esp_err_to_name(err))
                .to_str()
                .unwrap_or("UNKNOWN")
        };
        unsafe {
            esp_idf_sys::esp_http_client_cleanup(client);
        }
        anyhow::bail!(
            "HTTP POST {} failed: {} (code {}), detail: {}",
            url,
            err_name,
            err,
            if ctx.error_msg.is_empty() {
                "none"
            } else {
                &ctx.error_msg
            }
        );
    }

    unsafe {
        esp_idf_sys::esp_http_client_cleanup(client);
    }

    if status_code < 200 || status_code >= 300 {
        let body_preview = String::from_utf8_lossy(&ctx.body[..ctx.body.len().min(160)]).to_string();
        anyhow::bail!(
            "HTTP POST {} failed with status {} ({:?})",
            url,
            status_code,
            body_preview
        );
    }

    Ok(String::from_utf8(ctx.body)?)
}

/// Connects to an SSE (`text/event-stream`) endpoint and dispatches `(event_name, data)` callbacks
/// until `should_stop` becomes true, the stream ends, or an error/read-silence timeout occurs.
pub fn http_sse_stream<F>(
    url: &str,
    bearer_token: Option<&str>,
    should_stop: &std::sync::atomic::AtomicBool,
    mut on_event: F,
) -> anyhow::Result<()>
where
    F: FnMut(&str, &str),
{
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    info!("Connecting SSE stream: {}", url);
    let c_url = std::ffi::CString::new(url)?;

    let mut ctx = HttpContext {
        body: Vec::new(),
        error_msg: String::new(),
    };

    let config = esp_idf_sys::esp_http_client_config_t {
        url: c_url.as_ptr(),
        method: esp_idf_sys::esp_http_client_method_t_HTTP_METHOD_GET,
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        skip_cert_common_name_check: false,
        timeout_ms: 5000,
        buffer_size: 2048,
        buffer_size_tx: 512,
        event_handler: Some(http_event_handler),
        user_data: &mut ctx as *mut _ as *mut core::ffi::c_void,
        ..Default::default()
    };

    let client = unsafe { esp_idf_sys::esp_http_client_init(&config) };
    if client.is_null() {
        anyhow::bail!("Failed to initialize esp_http_client for SSE");
    }

    let ua = std::ffi::CString::new("ESP32C6-WeatherStation/1.0")?;
    let ua_hdr = std::ffi::CString::new("User-Agent")?;
    let acc = std::ffi::CString::new("text/event-stream")?;
    let acc_hdr = std::ffi::CString::new("Accept")?;
    let cc = std::ffi::CString::new("no-cache")?;
    let cc_hdr = std::ffi::CString::new("Cache-Control")?;
    unsafe {
        esp_idf_sys::esp_http_client_set_header(client, ua_hdr.as_ptr(), ua.as_ptr());
        esp_idf_sys::esp_http_client_set_header(client, acc_hdr.as_ptr(), acc.as_ptr());
        esp_idf_sys::esp_http_client_set_header(client, cc_hdr.as_ptr(), cc.as_ptr());
    }

    let auth_val_cstr;
    let auth_hdr_cstr;
    if let Some(tok) = bearer_token.filter(|t| !t.is_empty()) {
        auth_hdr_cstr = std::ffi::CString::new("Authorization")?;
        auth_val_cstr = std::ffi::CString::new(format!("Bearer {}", tok))?;
        unsafe {
            esp_idf_sys::esp_http_client_set_header(
                client,
                auth_hdr_cstr.as_ptr(),
                auth_val_cstr.as_ptr(),
            );
        }
    }

    let open_err = unsafe { esp_idf_sys::esp_http_client_open(client, 0) };
    if open_err != esp_idf_sys::ESP_OK {
        unsafe {
            esp_idf_sys::esp_http_client_cleanup(client);
        }
        anyhow::bail!("SSE open failed (code {})", open_err);
    }

    let content_len = unsafe { esp_idf_sys::esp_http_client_fetch_headers(client) };
    let status_code = unsafe { esp_idf_sys::esp_http_client_get_status_code(client) };
    if content_len < 0 || status_code != 200 {
        unsafe {
            esp_idf_sys::esp_http_client_close(client);
            esp_idf_sys::esp_http_client_cleanup(client);
        }
        anyhow::bail!("SSE handshake failed (status {}, len {})", status_code, content_len);
    }

    info!("SSE stream connected (status 200)");
    let mut read_buf = [0u8; 512];
    let mut line_buf = String::new();
    let mut event_name = String::from("message");
    let mut data_buf = String::new();
    let mut last_rx = Instant::now();

    let result: anyhow::Result<()> = loop {
        if should_stop.load(Ordering::Relaxed) {
            break Ok(());
        }

        let n = unsafe {
            esp_idf_sys::esp_http_client_read(
                client,
                read_buf.as_mut_ptr() as *mut core::ffi::c_char,
                read_buf.len() as core::ffi::c_int,
            )
        };

        if n > 0 {
            last_rx = Instant::now();
            let chunk = String::from_utf8_lossy(&read_buf[..n as usize]);
            line_buf.push_str(&chunk);

            while let Some(nl_pos) = line_buf.find('\n') {
                let raw_line = line_buf[..nl_pos].trim_end_matches('\r').to_string();
                line_buf.drain(..=nl_pos);

                if raw_line.is_empty() {
                    if !data_buf.is_empty() {
                        on_event(&event_name, &data_buf);
                        data_buf.clear();
                    }
                    event_name.clear();
                    event_name.push_str("message");
                } else if raw_line.starts_with(':') {
                    // SSE keepalive comment (: ping)
                } else if let Some(rest) = raw_line.strip_prefix("event:") {
                    event_name = rest.trim().to_string();
                } else if let Some(rest) = raw_line.strip_prefix("data:") {
                    if !data_buf.is_empty() {
                        data_buf.push('\n');
                    }
                    data_buf.push_str(rest.strip_prefix(' ').unwrap_or(rest));
                }
            }

            if line_buf.len() > 8192 {
                line_buf.clear();
            }
        } else if n == 0 {
            let is_complete = unsafe { esp_idf_sys::esp_http_client_is_complete_data_received(client) };
            if is_complete {
                break Err(anyhow::anyhow!("SSE stream closed by server"));
            }
            if last_rx.elapsed() > Duration::from_secs(70) {
                break Err(anyhow::anyhow!("SSE stream timed out without keepalive"));
            }
        } else {
            // Read timeout (EAGAIN) or socket error
            let errno = unsafe { esp_idf_sys::esp_http_client_get_errno(client) };
            if last_rx.elapsed() > Duration::from_secs(70) {
                break Err(anyhow::anyhow!("SSE stream silent > 70s (errno {})", errno));
            }
            if errno != 0 && errno != libc::EAGAIN && errno != libc::EWOULDBLOCK && errno != libc::ETIMEDOUT {
                break Err(anyhow::anyhow!("SSE read error (errno {})", errno));
            }
        }
    };

    unsafe {
        esp_idf_sys::esp_http_client_close(client);
        esp_idf_sys::esp_http_client_cleanup(client);
    }
    result
}
