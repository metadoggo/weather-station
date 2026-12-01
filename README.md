# ESP32-C6 Weather Station (iPixel 32×96 LED Matrix)

A dedicated embedded Rust application for the **ESP32-C6 (RISC-V architecture)** that turns the microcontroller into a wireless smart **Weather Station** displaying live local time, calendar, and hourly forecasts on an **iPixel 32×96 RGB LED matrix panel** via Bluetooth Low Energy (BLE Central).

---

## Features

- **5-Column Pixel Layout (96 × 32 LEDs)**:
  - **Column 0 (Current Info, 20px wide)**:
    - Day of week (`THU`, amber)
    - Date (`15 OCT`, soft cyan)
    - Real-time Clock (`17:40`, electric green with live pulsing colon)
  - **Columns 1–4 (4 Weather Forecast Slots, 19px wide each)**:
    - Clean time headers (`5pm`, `7pm`, `10pm`, `8am`)
    - 8×8 handcrafted pixel art weather condition icons (Clear/Sun, Partly Cloudy, Overcast, Rain, Heavy Rain, Thunderstorm, Snow, Fog)
    - Temperature color-coded to thermal sensation (`<5°C` ice blue, `5–14°C` green, `15–22°C` amber, `>22°C` warm orange)
    - Rain percentage (`10%`, `85%`) smoothly alternating with rain volume (`0.2m`, `2.4m`) and categorical rating (`SHWR`, `LGHT`, `DRIZ`, `HVY`, `DRY`)
    - 5×5 vector directional wind arrow (rotating to 8 compass points `N, NE, E, SE, S, SW, W, NW`) + wind speed in mph
- **Smart Active School-Day Window Rollover (8:00 AM – 10:00 PM)**:
  - Displays forecasts covering the next 9 active hours.
  - Automatically wraps past 10:00 PM directly into the next day starting at 8:00 AM (e.g. at 3:00 PM, 3 columns forecast today up to 10:00 PM and 1 column forecasts 8:00 AM tomorrow).
  - Clean headers with no redundant text labels.
- **100% Free Cloud APIs (No API Keys Required)**:
  - **IP Geolocation**: Auto-detects location and timezone using `http://ip-api.com/json/` on startup. Falls back to Central London (`51.5074° N, -0.1278° W`) if offline.
  - **Open-Meteo API**: Queries high-resolution hourly weather forecasts (`https://api.open-meteo.com/v1/forecast?...`).
  - **SNTP Time Sync**: Syncs accurate local time via `pool.ntp.org`.
- **Automatic 10-Minute Refresh**:
  - Automatically fetches updated weather data every 10 minutes in the background.
  - Clock and display tick locally every second.
- **Direct BLE Central Stream**:
  - Automatically discovers and connects to the iPixel controller advertising as `LED_BLE_...`.
  - Streams frames using GATT Write-Without-Response without dropped packets.

---

## Building

Requires the `esp` Rust toolchain (`espup`), `ldproxy`, `espflash` and optionally `just`.

ESP-IDF paths are **not** hard-coded in `.cargo/config.toml`. Pick one:

- **Let esp-idf-sys manage ESP-IDF (default):** with no `IDF_PATH` set, the first build downloads
  ESP-IDF v5.2.3 and its tools into `./.embuild` (several GB, needs `git` and Python 3). Later
  builds reuse it.
- **Use an existing ESP-IDF install:** copy `.env.example` to `.env` (gitignored) and set
  `IDF_PATH`, `ESP_IDF_PATH` and `IDF_TOOLS_PATH` (optionally `IDF_PYTHON_ENV_PATH`/`PYTHON`).
  `just` (`set dotenv-load`) and `flash.sh` load `.env` automatically. Plain `cargo` does not read
  `.env`, so export the same variables in your shell when calling `cargo` directly.

```bash
just build-all                         # both bins: weather-station, supermini-weather-station
cargo +esp build --release --bins      # same, with the variables exported in your shell
just test                              # cargo +esp test --no-run
```

## Flashing to ESP32-C6 or ESP32-C6 Supermini

Connect your ESP32-C6 or ESP32-C6 Supermini development board via USB:

```bash
# Auto-detects connected board (or defaults to Supermini 4MB) & monitors
just flash

# Or explicitly specify the target board:
just flash supermini       # ESP32-C6 Supermini (4MB Flash)
just flash c6              # ESP32-C6 DevKit (16MB Flash)

# Optional port argument:
just flash supermini /dev/cu.usbmodem1101
just flash /dev/cu.usbmodem1101
```

### Runtime iPixel Dimension Detection & Adaptive Styling

Once booted, the firmware connects to the iPixel matrix via BLE Central and queries the display matrix resolution (CMD `0x8001`):

- **96×32 Matrix**: Automatically activates 2-panel rotation with real-time clock, animated weather icons, and hourly forecast charts.
- **64×20 Matrix**: Automatically activates 4-screen rotation with compact current info, 2-slot timeline (NOW vs NEXT), tomorrow's school day summary, and weather summary.

---

## Configuration & Web Setup

Wi-Fi credentials and geolocation details are configured dynamically via a captive portal web interface and stored persistently in the ESP32's non-volatile memory (NVS):

1. **First Boot or Wi-Fi Disconnected**:
   - The ESP32 enables its onboard SoftAP (`WeatherStation-C6`; the per-device password is shown on the LED matrix setup screen).
   - The iPixel panel displays the SoftAP SSID, Password, and Setup IP (`192.168.71.1`).
   - Connecting any smartphone or PC opens the Captive Portal setup interface automatically.
   - The Web UI provides a Wi-Fi scanner, password toggle, and a 1-click **"Auto-Detect My Location"** button (detecting GPS coordinates and timezone).
   - The ESP32 validates the credentials live on the Station interface in Mixed mode before confirming and persisting them to NVS.
2. **Connected Operation**:
   - The SoftAP is automatically disabled to conserve power and RF spectrum for BLE.
   - The web interface remains reachable on your home network at `http://<device-ip>/`, but only **read-only**: it shows the current settings (never the Wi-Fi password or API key) and the last backend error. Settings can only be saved over the setup hotspot; save requests from the home network get `403`, and `/api/scan` is hotspot-only too.
   - **To change settings while Wi-Fi works:** hold the **BOOT** button (GPIO9) for 3 seconds. The SoftAP and captive DNS start next to the working Wi-Fi connection (Mixed mode) and the display shows the hotspot name, password and IP. The hotspot turns off after 10 minutes, or 1 minute after a successful save. If Wi-Fi drops during that time, the hotspot stays on as the normal fallback.
   - If Wi-Fi is ever lost, the device automatically reverts to `Configuration::Mixed`, keeps retrying connection in the background, and re-enables the SoftAP and on-display setup credentials.
3. **Remote Backend (optional)**:
   - Each station needs its own key. Add the station in the dashboard (**Stations**), copy its key (`wsk_...`, shown once), and enter it in the portal as **Station API key**. The station sends it as `Authorization: Bearer <key>` with every heartbeat (HTTPS only).
   - Station ID is optional because the key identifies the station. If you set it, it must match the station the key was issued for, otherwise the backend answers `403`.
   - Rejected heartbeats (`401` bad or revoked key, `403` station ID mismatch) are logged as errors and shown in the portal and in `/api/status` as `last_backend_error`.
4. **Before the first forecast:** the display shows `--` for weather (no built-in demo forecast) and `--:--` until the clock syncs.

Hardware & BLE defaults can still be fine-tuned in [src/config.rs](src/config.rs):

- `AP_SSID`: SoftAP fallback SSID (the password is generated randomly per device on first boot and stored in NVS).
- `BLE_TARGET_NAME_PREFIX`: Default prefix is `"LED_BLE_"`.
- `BLE_TARGET_ADDR_OVERRIDE`: Optional specific MAC address (leave empty to scan and connect automatically).
- `WEATHER_REFRESH_SECS`: Refresh interval (default 900s = 15 minutes).
- `DEFAULT_LATITUDE`, `DEFAULT_LONGITUDE`, `DEFAULT_CITY`, `DEFAULT_TIMEZONE`: Fallback coordinates if unconfigured.
