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
      --panel-bg: rgba(13, 17, 23, 0.55);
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
      min-block-size: 100dvh;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: safe center;
      padding: clamp(1rem, 2.5vw, 2rem);
    }
    .container {
      inline-size: 100%;
      max-inline-size: 1180px;
      background: var(--card-bg);
      border: 1px solid var(--card-border);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      border-radius: 16px;
      padding: clamp(1.25rem, 3vw, 2rem);
      box-shadow: 0 20px 40px rgba(0, 0, 0, 0.5);
    }
    .header {
      text-align: center;
      margin-block-end: 1.5rem;
    }
    .header-icon {
      font-size: 2.5rem;
      margin-block-end: 0.4rem;
      display: inline-block;
      filter: drop-shadow(0 4px 12px rgba(56, 189, 248, 0.4));
    }
    h1 {
      font-size: clamp(1.35rem, 1.15rem + 0.8vw, 1.65rem);
      font-weight: 700;
      letter-spacing: -0.02em;
    }
    p.subtitle {
      color: var(--text-muted);
      font-size: 0.9rem;
      margin-block-start: 0.25rem;
    }
    .sections-grid {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 300px), 1fr));
      gap: 1.25rem;
      align-items: stretch;
    }
    .section-card {
      background: var(--panel-bg);
      border: 1px solid var(--card-border);
      border-radius: 12px;
      padding: 1.25rem;
      display: flex;
      flex-direction: column;
      min-inline-size: 0;
    }
    .card-fields {
      flex: 1;
      min-inline-size: 0;
    }
    fieldset {
      border: none;
      margin: 0;
      padding: 0;
      min-inline-size: 0;
    }
    legend {
      font-size: 0.75rem;
      font-weight: 600;
      text-transform: uppercase;
      letter-spacing: 0.08em;
      color: var(--accent);
      margin-block-end: 0.85rem;
      display: block;
    }
    .form-group {
      margin-block-end: 1rem;
      min-inline-size: 0;
    }
    .field-header {
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 0.5rem;
      flex-wrap: wrap;
      margin-block-end: 0.35rem;
    }
    .field-header label {
      margin-block-end: 0;
    }
    label {
      display: block;
      font-size: 0.85rem;
      font-weight: 500;
      margin-block-end: 0.35rem;
      color: #c9d1d9;
    }
    .input-wrapper {
      position: relative;
      display: flex;
      align-items: center;
      min-inline-size: 0;
    }
    input, select {
      inline-size: 100%;
      min-inline-size: 0;
      min-block-size: 44px;
      padding: 0.65rem 0.9rem;
      background: var(--input-bg);
      border: 1px solid var(--input-border);
      border-radius: 8px;
      color: var(--text);
      font: inherit;
      font-size: max(1rem, 1em);
      line-height: 1.3;
      transition: border-color 0.2s ease, box-shadow 0.2s ease;
    }
    #password {
      padding-inline-end: 2.75rem;
    }
    input:focus, select:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 3px var(--focus-ring);
      outline: none;
    }
    input:focus-visible, select:focus-visible, button:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    input:user-invalid {
      border-color: var(--error);
    }
    .toggle-pass {
      position: absolute;
      inset-inline-end: 6px;
      background: none;
      border: none;
      color: var(--text-muted);
      cursor: pointer;
      font-size: 1.1rem;
      min-inline-size: 36px;
      min-block-size: 36px;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      border-radius: 6px;
    }
    .toggle-pass:hover { color: var(--text); }
    .row {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(min(100%, 120px), 1fr));
      gap: 0.75rem;
    }
    .btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 0.5rem;
      inline-size: 100%;
      min-block-size: 44px;
      padding: 0.75rem 1rem;
      font: inherit;
      font-size: 0.95rem;
      font-weight: 600;
      border-radius: 8px;
      border: none;
      cursor: pointer;
      transition: filter 0.2s ease, transform 0.2s ease, background-color 0.2s ease;
    }
    .btn-primary {
      background: linear-gradient(135deg, #0284c7, var(--accent));
      color: #04101e;
      box-shadow: 0 4px 15px rgba(56, 189, 248, 0.28);
    }
    .btn-primary:hover:not(:disabled) {
      filter: brightness(1.1);
      transform: translateY(-1px);
    }
    .btn-primary:disabled, .btn-secondary:disabled {
      opacity: 0.6;
      cursor: not-allowed;
    }
    .btn-secondary {
      background: #21262d;
      color: #c9d1d9;
      border: 1px solid #30363d;
      font-size: 0.8rem;
      min-block-size: 36px;
      padding: 0.4rem 0.75rem;
      inline-size: auto;
    }
    .btn-secondary:hover:not(:disabled) {
      background: #30363d;
      color: var(--text);
    }
    .btn-row {
      display: flex;
      justify-content: flex-end;
      margin-block-end: 0.75rem;
    }
    .card-actions {
      margin-block-start: auto;
      padding-block-start: 0.5rem;
    }
    .status-box {
      margin-block-start: 0.85rem;
      padding: 0.8rem 0.9rem;
      border-radius: 8px;
      font-size: 0.85rem;
      line-height: 1.4;
      display: none;
      align-items: center;
      gap: 0.6rem;
      word-break: break-word;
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
      flex-shrink: 0;
      inline-size: 16px;
      block-size: 16px;
      border: 2px solid rgba(255, 255, 255, 0.3);
      border-radius: 50%;
      border-top-color: currentColor;
      animation: spin 0.8s linear infinite;
    }
    @keyframes spin {
      to { transform: rotate(360deg); }
    }
    .notice {
      margin-block-end: 1.25rem;
      padding: 0.9rem 1rem;
      border-radius: 10px;
      font-size: 0.9rem;
      line-height: 1.45;
      background: rgba(250, 204, 21, 0.12);
      border: 1px solid rgba(250, 204, 21, 0.45);
      color: #fde68a;
    }
    .notice[hidden] { display: none; }
    .notice strong { color: #fef3c7; }
    .notice ol { margin: 0.5rem 0 0 1.25rem; }
    .hint {
      font-size: 0.75rem;
      color: var(--text-muted);
      margin-block-start: 0.35rem;
      line-height: 1.35;
    }
    .footer {
      text-align: center;
      font-size: 0.75rem;
      color: var(--text-muted);
      margin-block-start: 1.5rem;
    }
  </style>
</head>
<body>
  <div class="container">
    <div class="header">
      <div class="header-icon" aria-hidden="true">🌤️</div>
      <h1>Weather Station Setup</h1>
      <p class="subtitle">Configure Wi-Fi, Location &amp; Remote Backend</p>
    </div>

    <div id="readonly-notice" class="notice" role="note" hidden>
      <strong>Read-only:</strong> you are viewing this page over your home network. Settings can
      only be changed from the setup hotspot.
      <ol>
        <li>Hold the <strong>BOOT</strong> button on the station for 3 seconds.</li>
        <li>Join the Wi-Fi network <strong id="notice-ap-ssid">WeatherStation-C6</strong> using the password shown on the display.</li>
        <li>Open <strong id="notice-ap-ip">http://192.168.71.1/</strong>. The hotspot turns off after 10 minutes, or 1 minute after you save.</li>
      </ol>
    </div>

    <div id="backend-error" class="status-box" role="status" style="margin-block-end:1.25rem;"></div>

    <div class="sections-grid">
      <form id="wifi-form" class="section-card" action="/api/config/wifi" method="POST" aria-labelledby="wifi-heading">
        <fieldset class="card-fields">
          <legend id="wifi-heading">Wi-Fi Network</legend>

          <div class="form-group">
            <div class="field-header">
              <label for="ssid">Network Name (SSID)</label>
              <button type="button" class="btn btn-secondary" id="scan-btn">🔍 Scan</button>
            </div>
            <div class="input-wrapper">
              <input
                type="text"
                id="ssid"
                name="wifi_ssid"
                placeholder="Enter Wi-Fi SSID"
                required
                autocomplete="off"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
              >
            </div>
            <select id="ssid-select" aria-label="Scanned Wi-Fi networks" style="display:none; margin-block-start:0.5rem;">
              <option value="">-- Select Scanned Wi-Fi --</option>
            </select>
          </div>

          <div class="form-group">
            <label for="password">Password</label>
            <div class="input-wrapper">
              <input
                type="password"
                id="password"
                name="wifi_pass"
                placeholder="Wi-Fi Password"
                autocomplete="current-password"
              >
              <button
                type="button"
                class="toggle-pass"
                id="toggle-pass-btn"
                aria-pressed="false"
                aria-label="Show password"
              >👁️</button>
            </div>
          </div>
        </fieldset>

        <div class="card-actions">
          <button type="submit" class="btn btn-primary" id="save-wifi-btn">Save &amp; Connect Wi-Fi</button>
          <div id="wifi-status" class="status-box" role="status" aria-live="polite"></div>
        </div>
      </form>

      <form id="location-form" class="section-card" action="/api/config/location" method="POST" aria-labelledby="location-heading">
        <fieldset class="card-fields">
          <legend id="location-heading">Location &amp; Timezone</legend>

          <div class="btn-row">
            <button type="button" class="btn btn-secondary" id="detect-location-btn">📍 Auto-Detect My Location</button>
          </div>

          <div class="form-group">
            <label for="city">City Name</label>
            <input type="text" id="city" name="city" placeholder="e.g. London" value="London">
          </div>

          <div class="row">
            <div class="form-group">
              <label for="lat">Latitude</label>
              <input type="number" step="any" min="-90" max="90" id="lat" name="lat" placeholder="51.4217" value="51.4217">
            </div>
            <div class="form-group">
              <label for="lon">Longitude</label>
              <input type="number" step="any" min="-180" max="180" id="lon" name="lon" placeholder="-0.0345" value="-0.0345">
            </div>
          </div>

          <div class="form-group">
            <label for="timezone">Timezone</label>
            <input
              type="text"
              id="timezone"
              name="timezone"
              placeholder="e.g. Europe/London"
              value="Europe/London"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
            >
          </div>
        </fieldset>

        <div class="card-actions">
          <button type="submit" class="btn btn-primary" id="save-location-btn">Save Location</button>
          <div id="location-status" class="status-box" role="status" aria-live="polite"></div>
        </div>
      </form>

      <form id="backend-form" class="section-card" action="/api/config/backend" method="POST" aria-labelledby="backend-heading">
        <fieldset class="card-fields">
          <legend id="backend-heading">Remote Backend (Optional)</legend>

          <div class="form-group">
            <label for="backend-url">Backend URL</label>
            <input
              type="url"
              id="backend-url"
              name="backend_url"
              placeholder="https://weather-station-backend.example.workers.dev"
              autocorrect="off"
              autocapitalize="none"
              spellcheck="false"
            >
          </div>

          <div class="row">
            <div class="form-group">
              <label for="backend-key">Station API key (from the dashboard → Stations)</label>
              <input
                type="password"
                id="backend-key"
                name="backend_api_key"
                placeholder="wsk_… (required for a new backend URL)"
                autocomplete="off"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
              >
              <p class="hint">Each station has its own key. Add the station in the dashboard, then paste the key shown there.</p>
            </div>
            <div class="form-group">
              <label for="station-id">Station ID</label>
              <input
                type="text"
                id="station-id"
                name="station_id"
                placeholder="Optional (the key identifies the station)"
                autocorrect="off"
                autocapitalize="none"
                spellcheck="false"
              >
              <p class="hint">If set, it must match the station the key was issued for.</p>
            </div>
          </div>
        </fieldset>

        <div class="card-actions">
          <button type="submit" class="btn btn-primary" id="save-backend-btn">Save Backend</button>
          <div id="backend-status" class="status-box" role="status" aria-live="polite"></div>
        </div>
      </form>
    </div>

    <div class="footer">
      ESP32-C6 Adaptive Weather Station
    </div>
  </div>

  <script>
    const statusTimers = new Map();

    function setStatus(elementId, type, text, options = {}) {
      const { spinner = false, autoClearMs = 0 } = options;
      const box = document.getElementById(elementId);
      if (!box) return;

      const existingTimer = statusTimers.get(elementId);
      if (existingTimer) {
        clearTimeout(existingTimer);
        statusTimers.delete(elementId);
      }

      box.textContent = '';
      if (!type) {
        box.className = 'status-box';
        return;
      }

      box.className = 'status-box ' + type;
      if (spinner) {
        const spin = document.createElement('div');
        spin.className = 'spinner';
        spin.setAttribute('aria-hidden', 'true');
        box.appendChild(spin);
      }
      const msg = document.createElement('span');
      msg.textContent = text;
      box.appendChild(msg);

      if (autoClearMs > 0) {
        const timer = setTimeout(() => setStatus(elementId, '', ''), autoClearMs);
        statusTimers.set(elementId, timer);
      }
    }

    function setButtonBusy(btn, busyText, idleText, isBusy) {
      btn.disabled = isBusy;
      btn.textContent = '';
      if (isBusy) {
        const spin = document.createElement('div');
        spin.className = 'spinner';
        spin.setAttribute('aria-hidden', 'true');
        btn.appendChild(spin);
        btn.appendChild(document.createTextNode(busyText));
      } else {
        btn.textContent = idleText;
      }
    }

    async function loadCurrentConfig() {
      try {
        const res = await fetch('/api/status');
        if (!res.ok) return;
        const data = await res.json();
        if (data.ssid) document.getElementById('ssid').value = data.ssid;
        if (data.city) document.getElementById('city').value = data.city;
        if (data.lat != null) document.getElementById('lat').value = data.lat;
        if (data.lon != null) document.getElementById('lon').value = data.lon;
        if (data.timezone) document.getElementById('timezone').value = data.timezone;
        if (data.backend_url) document.getElementById('backend-url').value = data.backend_url;
        if (data.station_id) document.getElementById('station-id').value = data.station_id;
        if (data.has_backend_api_key) {
          document.getElementById('backend-key').placeholder = 'Configured (leave blank to keep)';
        }
        if (data.last_backend_error) {
          setStatus('backend-error', 'error', 'Backend: ' + data.last_backend_error);
        }
        if (data.can_edit === false) setReadOnly(data);
      } catch (e) {
        // Normal if in minimal initial state
      }
    }

    function setReadOnly(data) {
      if (data.ap_ssid) document.getElementById('notice-ap-ssid').textContent = data.ap_ssid;
      if (data.ap_ip) document.getElementById('notice-ap-ip').textContent = `http://${data.ap_ip}/`;
      document.getElementById('readonly-notice').hidden = false;
      document.querySelectorAll('form fieldset').forEach((fs) => { fs.disabled = true; });
      document.querySelectorAll('form button').forEach((btn) => { btn.disabled = true; });
    }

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
        list.forEach((net) => {
          const opt = document.createElement('option');
          opt.value = net.ssid;
          opt.textContent = `${net.ssid} (${net.rssi} dBm)`;
          select.appendChild(opt);
        });
        select.style.display = 'block';
        setStatus('wifi-status', 'info', `Found ${list.length} network(s).`, { autoClearMs: 4000 });
      } catch (e) {
        setStatus('wifi-status', 'error', 'Wi-Fi scan failed: ' + e.message);
      } finally {
        scanBtn.disabled = false;
        scanBtn.textContent = '🔍 Scan';
      }
    }

    function detectLocation() {
      if (!navigator.geolocation) {
        setStatus('location-status', 'error', 'Geolocation is not supported by your browser.');
        return;
      }
      try {
        const tz = Intl.DateTimeFormat().resolvedOptions().timeZone;
        if (tz) document.getElementById('timezone').value = tz;
      } catch (e) {}

      setStatus('location-status', 'info', 'Getting current GPS coordinates...', { spinner: true });
      navigator.geolocation.getCurrentPosition(
        (pos) => {
          document.getElementById('lat').value = pos.coords.latitude.toFixed(6);
          document.getElementById('lon').value = pos.coords.longitude.toFixed(6);
          setStatus('location-status', 'success', 'Coordinates and timezone detected!', { autoClearMs: 4000 });
        },
        (err) => {
          setStatus('location-status', 'error', 'Could not obtain location: ' + err.message);
        },
        { enableHighAccuracy: true, timeout: 8000 }
      );
    }

    async function postJson(url, payload) {
      const res = await fetch(url, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
      const data = await res.json();
      if (!res.ok || data.status !== 'ok') {
        throw new Error(data.message || 'Save failed.');
      }
      return data;
    }

    document.getElementById('toggle-pass-btn').addEventListener('click', (e) => {
      const btn = e.currentTarget;
      const pass = document.getElementById('password');
      const showing = pass.type === 'text';
      pass.type = showing ? 'password' : 'text';
      btn.setAttribute('aria-pressed', String(!showing));
      btn.setAttribute('aria-label', showing ? 'Show password' : 'Hide password');
    });

    document.getElementById('scan-btn').addEventListener('click', scanWifi);

    document.getElementById('ssid-select').addEventListener('change', (e) => {
      if (e.target.value) {
        document.getElementById('ssid').value = e.target.value;
      }
    });

    document.getElementById('detect-location-btn').addEventListener('click', detectLocation);

    document.getElementById('wifi-form').addEventListener('submit', async (e) => {
      e.preventDefault();
      const btn = document.getElementById('save-wifi-btn');
      const idleLabel = 'Save & Connect Wi-Fi';
      setButtonBusy(btn, 'Connecting...', idleLabel, true);
      setStatus('wifi-status', 'info', 'Testing Wi-Fi connection and saving credentials...', { spinner: true });

      try {
        const data = await postJson('/api/config/wifi', {
          wifi_ssid: document.getElementById('ssid').value.trim(),
          wifi_pass: document.getElementById('password').value,
        });
        setStatus(
          'wifi-status',
          'success',
          `Connected! Assigned IP: ${data.ip}. Switching to Live Weather display...`
        );
      } catch (err) {
        setStatus('wifi-status', 'error', err.message);
      } finally {
        setButtonBusy(btn, '', idleLabel, false);
      }
    });

    document.getElementById('location-form').addEventListener('submit', async (e) => {
      e.preventDefault();
      const latRaw = document.getElementById('lat').value.trim();
      const lonRaw = document.getElementById('lon').value.trim();
      const lat = latRaw === '' ? null : Number(latRaw);
      const lon = lonRaw === '' ? null : Number(lonRaw);

      if ((lat !== null && !Number.isFinite(lat)) || (lon !== null && !Number.isFinite(lon))) {
        setStatus('location-status', 'error', 'Latitude and longitude must be valid numbers.');
        return;
      }

      const btn = document.getElementById('save-location-btn');
      const idleLabel = 'Save Location';
      setButtonBusy(btn, 'Saving...', idleLabel, true);
      setStatus('location-status', 'info', 'Saving location and refreshing weather...', { spinner: true });

      try {
        const data = await postJson('/api/config/location', {
          city: document.getElementById('city').value.trim() || null,
          lat,
          lon,
          timezone: document.getElementById('timezone').value.trim() || null,
        });
        setStatus(
          'location-status',
          'success',
          `Saved location (${data.city}). Weather refresh queued.`,
          { autoClearMs: 5000 }
        );
      } catch (err) {
        setStatus('location-status', 'error', err.message);
      } finally {
        setButtonBusy(btn, '', idleLabel, false);
      }
    });

    document.getElementById('backend-form').addEventListener('submit', async (e) => {
      e.preventDefault();
      const btn = document.getElementById('save-backend-btn');
      const idleLabel = 'Save Backend';
      setButtonBusy(btn, 'Saving...', idleLabel, true);
      setStatus('backend-status', 'info', 'Saving remote backend settings...', { spinner: true });

      try {
        const data = await postJson('/api/config/backend', {
          backend_url: document.getElementById('backend-url').value.trim() || null,
          backend_api_key: document.getElementById('backend-key').value.trim() || null,
          station_id: document.getElementById('station-id').value.trim() || null,
        });
        const keyInput = document.getElementById('backend-key');
        keyInput.value = '';
        if (data.has_backend_api_key) {
          keyInput.placeholder = 'Configured (leave blank to keep)';
        }
        const msg = data.configured
          ? (data.station_id
              ? `Saved backend settings (Station: ${data.station_id}).`
              : 'Saved backend settings.')
          : 'Remote backend cleared.';
        setStatus('backend-status', 'success', msg, { autoClearMs: 5000 });
      } catch (err) {
        setStatus('backend-status', 'error', err.message);
      } finally {
        setButtonBusy(btn, '', idleLabel, false);
      }
    });

    loadCurrentConfig();
  </script>
</body>
</html>
"#;
