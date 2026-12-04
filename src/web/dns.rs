use log::*;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct DnsCaptiveServer {
    running: Arc<AtomicBool>,
}

impl DnsCaptiveServer {
    pub fn start(target_ip: Ipv4Addr) -> anyhow::Result<Self> {
        let socket = UdpSocket::bind("0.0.0.0:53")?;
        socket.set_read_timeout(Some(Duration::from_millis(500)))?;

        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();

        info!(
            "Captive DNS server started on UDP 0.0.0.0:53 (redirecting to {})",
            target_ip
        );

        std::thread::Builder::new()
            .name("captive_dns".into())
            .stack_size(4096)
            .spawn(move || {
                let mut query_buf = [0u8; 512];
                let mut resp_buf = [0u8; 512];
                let ip_octets = target_ip.octets();

                while running_clone.load(Ordering::Relaxed) {
                    match socket.recv_from(&mut query_buf) {
                        Ok((size, src)) => {
                            if size < 12 {
                                continue;
                            }
                            if let Some(resp_len) =
                                build_dns_response(&query_buf[..size], &mut resp_buf, &ip_octets)
                            {
                                let _ = socket.send_to(&resp_buf[..resp_len], src);
                            }
                        }
                        Err(ref e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut =>
                        {
                            // Timeout: continue loop to inspect running flag
                        }
                        Err(e) => {
                            warn!("DNS socket recv error: {:?}", e);
                            std::thread::sleep(Duration::from_millis(200));
                        }
                    }
                }
                info!("Captive DNS server stopped");
            })?;

        Ok(Self { running })
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Drop for DnsCaptiveServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn build_dns_response(query: &[u8], resp: &mut [u8; 512], ip: &[u8; 4]) -> Option<usize> {
    if query.len() < 12 {
        return None;
    }

    let qdcount = u16::from_be_bytes([query[4], query[5]]);
    if qdcount == 0 {
        return None;
    }

    // Traverse QNAME
    let mut idx = 12;
    while idx < query.len() {
        let len = query[idx] as usize;
        if len == 0 {
            idx += 1;
            break;
        }
        idx += 1 + len;
    }

    // QTYPE (2 bytes) + QCLASS (2 bytes)
    if idx + 4 > query.len() {
        return None;
    }
    let qend = idx + 4;

    let total_len = qend + 16;
    if total_len > resp.len() {
        return None;
    }

    // Copy query header & question section
    resp[..qend].copy_from_slice(&query[..qend]);

    // Response Flags: QR=1 (response), AA=1 (authoritative), RA=1, RCODE=0 (no error)
    resp[2] = 0x81;
    resp[3] = 0x80;

    // ANCOUNT = 1
    resp[6] = 0x00;
    resp[7] = 0x01;

    // NSCOUNT = 0, ARCOUNT = 0
    resp[8] = 0x00;
    resp[9] = 0x00;
    resp[10] = 0x00;
    resp[11] = 0x00;

    // Answer Resource Record:
    // Name pointer -> offset 12 (0xc00c)
    let mut a = qend;
    resp[a..a + 2].copy_from_slice(&[0xc0, 0x0c]);
    a += 2;
    // Type A (0x0001)
    resp[a..a + 2].copy_from_slice(&[0x00, 0x01]);
    a += 2;
    // Class IN (0x0001)
    resp[a..a + 2].copy_from_slice(&[0x00, 0x01]);
    a += 2;
    // TTL 60 seconds
    resp[a..a + 4].copy_from_slice(&[0x00, 0x00, 0x00, 0x3c]);
    a += 4;
    // Data Length: 4 bytes
    resp[a..a + 2].copy_from_slice(&[0x00, 0x04]);
    a += 2;
    // IP address bytes
    resp[a..a + 4].copy_from_slice(ip);
    a += 4;

    Some(a)
}
