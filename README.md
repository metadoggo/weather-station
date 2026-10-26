# ESP32-C6 School Weather Station (iPixel 32×96 LED Matrix)

A dedicated embedded Rust application for the **ESP32-C6 (RISC-V architecture)** that turns the microcontroller into a wireless smart **School Weather Station** displaying live local time, calendar, and hourly forecasts on an **iPixel 32×96 RGB LED matrix panel** via Bluetooth Low Energy (BLE Central).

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
  - **Open-Meteo API**: Queries high-resolution hourly weather forecasts (`http://api.open-meteo.com/v1/forecast?...`).
  - **SNTP Time Sync**: Syncs accurate local time via `pool.ntp.org`.
- **Automatic 10-Minute Refresh**:
  - Automatically fetches updated weather data every 10 minutes in the background.
  - Clock and display tick locally every second.
- **Direct BLE Central Stream**:
  - Automatically discovers and connects to the iPixel controller advertising as `LED_BLE_...`.
  - Streams frames using GATT Write-Without-Response without dropped packets.

---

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
   - The ESP32 enables its onboard SoftAP (`WeatherStation-C6`, password: `12345678`).
   - The iPixel panel displays the SoftAP SSID, Password, and Setup IP (`192.168.71.1`).
   - Connecting any smartphone or PC opens the Captive Portal setup interface automatically.
   - The Web UI provides a Wi-Fi scanner, password toggle, and a 1-click **"Auto-Detect My Location"** button (detecting GPS coordinates and timezone).
   - The ESP32 validates the credentials live on the Station interface in Mixed mode before confirming and persisting them to NVS.
2. **Connected Operation**:
   - The SoftAP is automatically disabled to conserve power and RF spectrum for BLE.
   - The web interface remains accessible on your local home network at `http://<device-ip>/`.
   - If Wi-Fi is ever lost, the device automatically reverts to `Configuration::Mixed`, keeps retrying connection in the background, and re-enables the SoftAP and on-display setup credentials.

Hardware & BLE defaults can still be fine-tuned in [src/config.rs](file:///Users/huy/Workspace/Radiant/school-weather-station/src/config.rs):
- `AP_SSID` & `AP_PASS`: SoftAP fallback credentials.
- `BLE_TARGET_NAME_PREFIX`: Default prefix is `"LED_BLE_"`.
- `BLE_TARGET_ADDR_OVERRIDE`: Optional specific MAC address (leave empty to scan and connect automatically).
- `WEATHER_REFRESH_SECS`: Refresh interval (default 900s = 15 minutes).
- `DEFAULT_LATITUDE`, `DEFAULT_LONGITUDE`, `DEFAULT_CITY`, `DEFAULT_TIMEZONE`: Fallback coordinates if unconfigured.
