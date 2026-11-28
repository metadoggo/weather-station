pub const INDEX_HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Weather Station Setup</title>
  <style>
    :root {
      --bg: #0d1117;
      --card-bg: rgba(22, 27, 34, 0.85);
      --card-border: rgba(48, 54, 61, 0.8);
      --accent: #38bdf8;
      --accent-hover: #0284c7;
      --success: #22c55e;
      --error: #ef4444;
      --text: #f0f6fc;
      --text-muted: #8b949e;
      --input-bg: #161b22;
      --input-border: #30363d;
      --focus-ring: rgba(56, 189, 248, 0.4);
    }
    * { box-sizing: border-box; margin: 0; padding: 0; }
    body {
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
      background: radial-gradient(circle at 50% 0%, #1e293b, var(--bg));
      color: var(--text);
      min-height: 100vh;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      padding: 1.5rem;
    }
    .container {
      width: 100%;
      max-width: 440px;
      background: var(--card-bg);
      border: 1px solid var(--card-border);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      border-radius: 16px;
      padding: 2rem;
      box-shadow: 0 20px 40px rgba(0,0,0,0.5);
    }
    .header {
      text-align: center;
      margin-bottom: 1.75rem;
    }
    .header-icon {
      font-size: 2.75rem;
      margin-bottom: 0.5rem;
      display: inline-block;
      filter: drop-shadow(0 4px 12px rgba(56, 189, 248, 0.4));
    }
    h1 {
      font-size: 1.5rem;
      font-weight: 700;
      letter-spacing: -0.02em;
    }
    p.subtitle {
      color: var(--text-muted);
      font-size: 0.875rem;
      margin-top: 0.25rem;
    }
    fieldset {
      border: none;
      margin-bottom: 1.5rem;
    }
    legend {
      font-size: 0.75rem;
      font-weight: 600;
      text-transform: uppercase;
      letter-spacing: 0.08em;
      color: var(--accent);
      margin-bottom: 0.75rem;
      display: block;
    }
    .form-group {
      margin-bottom: 1rem;
    }
    label {
      display: block;
      font-size: 0.85rem;
      font-weight: 500;
      margin-bottom: 0.4rem;
      color: #c9d1d9;
    }
    .input-wrapper {
      position: relative;
      display: flex;
    }
    input, select {
      width: 100%;
      padding: 0.75rem 0.9rem;
      background: var(--input-bg);
      border: 1px solid var(--input-border);
      border-radius: 8px;
      color: var(--text);
      font-size: 0.95rem;
      transition: all 0.2s ease;
      outline: none;
    }
    input:focus, select:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 3px var(--focus-ring);
    }
    .toggle-pass {
      position: absolute;
      right: 12px;
      top: 50%;
      transform: translateY(-50%);
      background: none;
      border: none;
      color: var(--text-muted);
      cursor: pointer;
      font-size: 1.1rem;
      padding: 4px;
    }
    .toggle-pass:hover { color: var(--text); }
    .row {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 0.75rem;
    }
    .btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.5rem;
      width: 100%;
      padding: 0.85rem;
      font-size: 0.95rem;
      font-weight: 600;
      border-radius: 8px;
      border: none;
      cursor: pointer;
      transition: all 0.2s ease;
    }
    .btn-primary {
      background: linear-gradient(135deg, #0284c7, var(--accent));
      color: #04101e;
      box-shadow: 0 4px 15px rgba(56, 189, 248, 0.3);
    }
    .btn-primary:hover:not(:disabled) {
      filter: brightness(1.1);
      transform: translateY(-1px);
    }
    .btn-primary:disabled {
      opacity: 0.6;
      cursor: not-allowed;
    }
    .btn-secondary {
      background: #21262d;
      color: #c9d1d9;
      border: 1px solid #30363d;
      font-size: 0.8rem;
      padding: 0.45rem 0.75rem;
      width: auto;
      margin-top: 0.35rem;
    }
    .btn-secondary:hover {
      background: #30363d;
      color: var(--text);
    }
    .btn-row {
      display: flex;
      justify-content: flex-end;
      margin-bottom: 0.5rem;
    }
    .status-box {
      margin-top: 1.25rem;
      padding: 0.9rem;
      border-radius: 8px;
      font-size: 0.875rem;
      display: none;
      align-items: center;
      gap: 0.6rem;
    }
    .status-box.info {
      background: rgba(56, 189, 248, 0.15);
      border: 1px solid rgba(56, 189, 248, 0.4);
      color: #7dd3fc;
      display: flex;
    }
    .status-box.success {
      background: rgba(34, 197, 94, 0.15);
      border: 1px solid rgba(34, 197, 94, 0.4);
      color: #86efac;
      display: flex;
    }
    .status-box.error {
      background: rgba(239, 68, 68, 0.15);
      border: 1px solid rgba(239, 68, 68, 0.4);
      color: #fca5a5;
      display: flex;
    }
    .spinner {
      width: 18px;
      height: 18px;
      border: 2px solid rgba(255,255,255,0.3);
      border-radius: 50%;
      border-top-color: currentColor;
      animation: spin 0.8s linear infinite;
    }
    @keyframes spin {
      to { transform: rotate(360deg); }
    }
    .footer {
      text-align: center;
      font-size: 0.75rem;
      color: var(--text-muted);
      margin-top: 1.5rem;
    }
  </style>
</head>
<body>
  <div class="container">
    <div class="header">
      <div class="header-icon">🌤️</div>
      <h1>Weather Station Setup</h1>
      <p class="subtitle">Configure Wi-Fi and Geolocation</p>
    </div>

    <form id="setup-form" onsubmit="handleSave(event)">
      <fieldset>
        <legend>Wi-Fi Network</legend>
        <div class="form-group">
          <div style="display:flex; justify-content:space-between; align-items:center;">
            <label for="ssid">Network Name (SSID)</label>
            <button type="button" class="btn btn-secondary" id="scan-btn" onclick="scanWifi()">🔍 Scan</button>
          </div>
          <div class="input-wrapper" style="margin-top:0.3rem;">
            <input type="text" id="ssid" name="ssid" placeholder="Enter Wi-Fi SSID" required autocomplete="off">
          </div>
          <select id="ssid-select" style="display:none; margin-top:0.4rem;" onchange="onSelectSsid()">
            <option value="">-- Select Scanned Wi-Fi --</option>
          </select>
        </div>

        <div class="form-group">
          <label for="password">Password</label>
          <div class="input-wrapper">
            <input type="password" id="password" name="password" placeholder="Wi-Fi Password">
            <button type="button" class="toggle-pass" onclick="togglePassVisibility()">👁️</button>
          </div>
        </div>
      </fieldset>

      <fieldset>
        <legend>Location & Timezone</legend>
        <div class="btn-row">
          <button type="button" class="btn btn-secondary" onclick="detectLocation()">📍 Auto-Detect My Location</button>
        </div>

        <div class="form-group">
          <label for="city">City Name</label>
          <input type="text" id="city" name="city" placeholder="e.g. London" value="London">
        </div>

        <div class="row">
          <div class="form-group">
            <label for="lat">Latitude</label>
            <input type="number" step="any" id="lat" name="lat" placeholder="51.4217" value="51.4217">
          </div>
          <div class="form-group">
            <label for="lon">Longitude</label>
            <input type="number" step="any" id="lon" name="lon" placeholder="-0.0345" value="-0.0345">
          </div>
        </div>

        <div class="form-group">
          <label for="timezone">Timezone</label>
          <input type="text" id="timezone" name="timezone" placeholder="e.g. Europe/London" value="Europe/London">
        </div>
      </fieldset>

      <fieldset>
        <legend>Remote Backend (Optional)</legend>
        <div class="form-group">
          <label for="backend-url">Backend URL</label>
          <input type="url" id="backend-url" name="backend_url" placeholder="https://weather-station-backend.example.workers.dev">
        </div>
        <div class="row">
          <div class="form-group">
            <label for="backend-key">Device API Key</label>
            <input type="password" id="backend-key" name="backend_api_key" placeholder="Leave blank to keep">
          </div>
          <div class="form-group">
            <label for="station-id">Station ID</label>
            <input type="text" id="station-id" name="station_id" placeholder="default" value="default">
          </div>
        </div>
      </fieldset>

      <button type="submit" class="btn btn-primary" id="save-btn">
        <span>Save & Connect</span>
      </button>

      <div id="status-box" class="status-box"></div>
    </form>

    <div class="footer">
      ESP32-C6 Adaptive Weather Station
    </div>
  </div>

  <script>
    function togglePassVisibility() {
      const pass = document.getElementById('password');
      pass.type = pass.type === 'password' ? 'text' : 'password';
    }

    async function loadCurrentConfig() {
      try {
        const res = await fetch('/api/status');
        if (res.ok) {
          const data = await res.json();
          if (data.ssid) document.getElementById('ssid').value = data.ssid;
          if (data.city) document.getElementById('city').value = data.city;
          if (data.lat) document.getElementById('lat').value = data.lat;
          if (data.lon) document.getElementById('lon').value = data.lon;
          if (data.timezone) document.getElementById('timezone').value = data.timezone;
          if (data.backend_url) document.getElementById('backend-url').value = data.backend_url;
          if (data.station_id) document.getElementById('station-id').value = data.station_id;
          if (data.has_backend_api_key) {
            document.getElementById('backend-key').placeholder = 'Configured (leave blank to keep)';
          }
        }
      } catch (e) {
        // Normal if in minimal initial state
      }
    }
    loadCurrentConfig();

    async function scanWifi() {
      const scanBtn = document.getElementById('scan-btn');
      const select = document.getElementById('ssid-select');
      scanBtn.disabled = true;
      scanBtn.textContent = 'Scanning...';
      try {
        const res = await fetch('/api/scan');
        if (!res.ok) throw new Error('Scan failed');
        const list = await res.json();
        select.innerHTML = '<option value="">-- Select Scanned Wi-Fi --</option>';
        list.forEach(net => {
          const opt = document.createElement('option');
          opt.value = net.ssid;
          opt.textContent = `${net.ssid} (${net.rssi} dBm)`;
          select.appendChild(opt);
        });
        select.style.display = 'block';
      } catch (e) {
        alert('Wi-Fi scan failed: ' + e.message);
      } finally {
        scanBtn.disabled = false;
        scanBtn.textContent = '🔍 Scan';
      }
    }

    function onSelectSsid() {
      const select = document.getElementById('ssid-select');
      if (select.value) {
        document.getElementById('ssid').value = select.value;
      }
    }

    function detectLocation() {
      if (!navigator.geolocation) {
        alert('Geolocation is not supported by your browser.');
        return;
      }
      try {
        const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
        if (tz) document.getElementById('timezone').value = tz;
      } catch (e) {}

      showStatus('info', '<div class="spinner"></div> Getting current GPS coordinates...');
      navigator.geolocation.getCurrentPosition(
        (pos) => {
          document.getElementById('lat').value = pos.coords.latitude.toFixed(6);
          document.getElementById('lon').value = pos.coords.longitude.toFixed(6);
          showStatus('success', '📍 Coordinates and timezone detected!');
          setTimeout(clearStatus, 3000);
        },
        (err) => {
          showStatus('error', 'Could not obtain location: ' + err.message);
        },
        { enableHighAccuracy: true, timeout: 8000 }
      );
    }

    function showStatus(type, msgHtml) {
      const box = document.getElementById('status-box');
      box.className = 'status-box ' + type;
      box.innerHTML = msgHtml;
    }

    function clearStatus() {
      const box = document.getElementById('status-box');
      box.className = 'status-box';
      box.innerHTML = '';
      box.style.display = 'none';
    }

    async function handleSave(e) {
      e.preventDefault();
      const saveBtn = document.getElementById('save-btn');
      saveBtn.disabled = true;
      saveBtn.innerHTML = '<div class="spinner"></div> Connecting to Wi-Fi...';

      const payload = {
        wifi_ssid: document.getElementById('ssid').value.trim(),
        wifi_pass: document.getElementById('password').value,
        city: document.getElementById('city').value.trim(),
        lat: parseFloat(document.getElementById('lat').value),
        lon: parseFloat(document.getElementById('lon').value),
        timezone: document.getElementById('timezone').value.trim(),
        backend_url: document.getElementById('backend-url').value.trim() || null,
        backend_api_key: document.getElementById('backend-key').value.trim() || null,
        station_id: document.getElementById('station-id').value.trim() || null
      };

      showStatus('info', '<div class="spinner"></div> Testing Wi-Fi connection and saving credentials...');

      try {
        const res = await fetch('/api/config', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload)
        });

        const data = await res.json();
        if (res.ok && data.status === 'ok') {
          showStatus('success', `✅ Connected successfully! Assigned IP: <strong>${data.ip}</strong>.<br>Switching to Live Weather display...`);
          saveBtn.innerHTML = 'Connected!';
        } else {
          showStatus('error', `❌ ${data.message || 'Connection failed. Please check password and try again.'}`);
          saveBtn.disabled = false;
          saveBtn.innerHTML = 'Save & Connect';
        }
      } catch (err) {
        showStatus('error', 'Request failed: ' + err.message);
        saveBtn.disabled = false;
        saveBtn.innerHTML = 'Save & Connect';
      }
    }
  </script>
</body>
</html>
"#;
