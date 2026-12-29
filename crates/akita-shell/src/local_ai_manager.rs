//! Native Local AI process & telemetry manager matching `akita-notch` (`Tintero` + `llama-server`).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use akita_ai_runtime::local_controller::is_tcp_port_listening_passive;
use akita_win32::detect_local_ai_process_hint;
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::{info, warn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const TINTERO_NEON_ENV: &[(&str, &str)] = &[
    ("TINTERO_QWEN4_KV", "q4"),
    ("TINTERO_QWEN4_ELASTIC", "1"),
    ("TINTERO_QWEN4_PREFIX", "1"),
    ("TINTERO_QWEN4_HIT_OVERLAP", "1"),
    ("TINTERO_QWEN4_CACHE_GRAPH", "1"),
    ("TINTERO_QWEN4_DRAFT_N", "5"),
    ("TINTERO_QWEN4_HEAD_PROXY", "1"),
    ("TINTERO_QWEN4_PLE_ROW_CACHE", "1"),
    ("TINTERO_QWEN4_PLE_READ_AHEAD", "1"),
    ("TINTERO_QWEN4_VRAM_RESERVE_MIB", "900"),
    ("TINTERO_QWEN4_HOST_CACHE_MIB", "16384"),
    ("TINTERO_QWEN4_SLOT_PARK_MIB", "4096"),
];

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelDef {
    pub id: String,
    pub name: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    pub port: Option<u16>,
    pub model: Option<String>,
    pub draft: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    pub tintero_dir: Option<String>,
    pub tintero_config: Option<String>,
}

fn default_engine() -> String {
    "llama-cpp".to_owned()
}

impl LocalModelDef {
    fn effective_port(&self, default_port: u16) -> u16 {
        if let Some(p) = self.port {
            return p;
        }
        if self.engine == "tintero" {
            8085
        } else {
            default_port
        }
    }
}

#[derive(Debug, Clone)]
pub struct LocalAiConfig {
    pub host: String,
    pub port: u16,
    pub server_exe: PathBuf,
    pub selected: String,
    pub models: Vec<LocalModelDef>,
}

impl LocalAiConfig {
    pub fn load() -> Self {
        let default_exe = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from(r"C:\Users\akita\AppData\Local"))
            .join("Programs")
            .join("llama-cpp")
            .join("llama-server.exe");

        // Read user's existing akita-notch/config.json (read-only) so Tintero & Qwen4 Cyber paths/args match 100%.
        if let Some(home) = dirs::home_dir() {
            let legacy = home
                .join("Documents")
                .join("Proyectos")
                .join("akita-notch")
                .join("config.json");
            if let Ok(text) = std::fs::read_to_string(legacy)
                && let Ok(root) = serde_json::from_str::<Value>(&text)
                && let Some(la) = root.get("localAi")
            {
                let host = la
                    .get("host")
                    .and_then(Value::as_str)
                    .unwrap_or("127.0.0.1")
                    .to_owned();
                let port = la
                    .get("port")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .unwrap_or(8080);
                let server_exe = la
                    .get("serverExe")
                    .and_then(Value::as_str)
                    .map_or_else(|| default_exe.clone(), PathBuf::from);
                let models: Vec<LocalModelDef> = la
                    .get("models")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let selected = la
                    .get("selected")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| models.first().map(|m| m.id.clone()))
                    .unwrap_or_default();
                if !models.is_empty() {
                    return Self {
                        host,
                        port,
                        server_exe,
                        selected,
                        models,
                    };
                }
            }
        }

        Self {
            host: "127.0.0.1".to_owned(),
            port: 8080,
            server_exe: default_exe,
            selected: "tintero-iq3".to_owned(),
            models: vec![
                LocalModelDef {
                    id: "tintero-q4".to_owned(),
                    name: "Tintero Q4".to_owned(),
                    engine: "tintero".to_owned(),
                    port: Some(8085),
                    model: Some(r"E:\Qwen4-35B-A3B-Cyber\Qwen4-35B-A3B-Cyber-Q4_K_M.gguf".to_owned()),
                    draft: None,
                    args: Vec::new(),
                    tintero_dir: Some(r"C:\Users\akita\Documents\Proyectos\tintero".to_owned()),
                    tintero_config: Some(r"docs\qwen4\rtx4070-12gb-dflash2.json".to_owned()),
                },
                LocalModelDef {
                    id: "tintero-iq3".to_owned(),
                    name: "Tintero IQ3 Turbo".to_owned(),
                    engine: "tintero".to_owned(),
                    port: Some(8085),
                    model: Some(
                        r"E:\Qwen4-35B-A3B-Cyber\Qwen4-35B-A3B-Cyber-GSQ-RCO-IQ3_XXS-00001-of-00002.gguf"
                            .to_owned(),
                    ),
                    draft: None,
                    args: Vec::new(),
                    tintero_dir: Some(r"C:\Users\akita\Documents\Proyectos\tintero".to_owned()),
                    tintero_config: Some(r"docs\qwen4\rtx4070-12gb-iq3-dflash2.json".to_owned()),
                },
                LocalModelDef {
                    id: "qwen4-cyber".to_owned(),
                    name: "Qwen4 Cyber".to_owned(),
                    engine: "llama-cpp".to_owned(),
                    port: Some(8080),
                    model: Some(r"E:\Qwen4-35B-A3B-Cyber\Qwen4-35B-A3B-Cyber-Q4_K_M.gguf".to_owned()),
                    draft: Some(r"E:\Qwen4-35B-A3B-Cyber\mtp-Qwen4-35B-A3B-Q4_0.gguf".to_owned()),
                    args: vec![
                        "-ngl".into(),
                        "99".into(),
                        "-np".into(),
                        "1".into(),
                        "-c".into(),
                        "65536".into(),
                        "-fa".into(),
                        "on".into(),
                        "-ctk".into(),
                        "q4_0".into(),
                        "-ctv".into(),
                        "q4_0".into(),
                        "-t".into(),
                        "12".into(),
                        "--jinja".into(),
                        "--backend-sampling".into(),
                    ],
                    tintero_dir: None,
                    tintero_config: None,
                },
            ],
        }
    }
}

#[derive(Default)]
struct MetricsPrev {
    prompt_tok: u64,
    prompt_sec: f64,
    gen_tok: u64,
    gen_sec: f64,
}

#[derive(Default)]
struct LastRates {
    prefill_tok_s: f64,
    gen_tok_s: f64,
    prompt_tok: u64,
    gen_tok: u64,
    reused_tok: u64,
}

pub struct LocalAiManager {
    pub cfg: LocalAiConfig,
    child: Option<Child>,
    last_error: String,
    last_port: u16,
    prev: Option<MetricsPrev>,
    last: LastRates,
    hist_prefill: VecDeque<f64>,
    hist_gen: VecDeque<f64>,
    gpu_cache: Option<(Instant, Value)>,
    script_probe_cache: Option<(Instant, bool)>,
    live_model_cache: Option<(u16, Instant, String)>,
}

impl LocalAiManager {
    pub fn new() -> Self {
        let cfg = LocalAiConfig::load();
        Self {
            cfg,
            child: None,
            last_error: String::new(),
            last_port: 0,
            prev: None,
            last: LastRates::default(),
            hist_prefill: VecDeque::from(vec![0.0; 24]),
            hist_gen: VecDeque::from(vec![0.0; 24]),
            gpu_cache: None,
            script_probe_cache: None,
            live_model_cache: None,
        }
    }

    pub fn select(&mut self, id: &str) {
        if self.cfg.models.iter().any(|m| m.id == id) {
            id.clone_into(&mut self.cfg.selected);
        }
    }

    pub fn active_api_url(&self) -> String {
        let port = if self.last_port != 0 {
            self.last_port
        } else {
            self.selected_model()
                .map_or(self.cfg.port, |m| m.effective_port(self.cfg.port))
        };
        format!("http://{}:{port}/v1", self.cfg.host)
    }

    fn selected_model(&self) -> Option<&LocalModelDef> {
        self.cfg
            .models
            .iter()
            .find(|m| m.id == self.cfg.selected)
            .or_else(|| self.cfg.models.first())
    }

    fn reap_child(&mut self) {
        if let Some(child) = self.child.as_mut()
            && let Ok(Some(status)) = child.try_wait()
        {
            if !status.success() && self.last_error.is_empty() {
                self.last_error = format!("El proceso terminó con código {status}");
            }
            self.child = None;
        }
    }

    pub fn stop(&mut self) {
        self.last_error.clear();
        self.prev = None;
        self.last = LastRates::default();
        self.script_probe_cache = None;
        self.live_model_cache = None;
        self.hist_prefill = VecDeque::from(vec![0.0; 24]);
        self.hist_gen = VecDeque::from(vec![0.0; 24]);
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        // Stop managed/external Tintero (:8085) and llama-server (:8080) processes bound on loopback/wildcard
        // without touching system/network proxies (`tailscaled`, `svchost`), unrelated agents (:8086), or $PID itself.
        let cmd = "$ports = @(8080,8085); \
            Get-NetTCPConnection -LocalPort $ports -State Listen -ErrorAction SilentlyContinue | \
            Where-Object { $_.LocalAddress -in @('127.0.0.1','0.0.0.0','::1','::') } | \
            Select-Object -ExpandProperty OwningProcess -Unique | \
            ForEach-Object { if ($_ -gt 4 -and $_ -ne $PID) { $p = Get-Process -Id $_ -ErrorAction SilentlyContinue; if ($p -and $p.ProcessName -notin @('svchost','tailscaled','System')) { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue } } }; \
            Get-Process -Name 'llama-server','tintero','tintero-server','tintero-qwen4' -ErrorAction SilentlyContinue | \
            Stop-Process -Force -ErrorAction SilentlyContinue; \
            Get-CimInstance Win32_Process -Filter \"Name='python.exe' OR Name='pythonw.exe' OR Name='powershell.exe' OR Name='pwsh.exe'\" -ErrorAction SilentlyContinue | \
            Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -and ($_.CommandLine -match '(?i)(?:^|[\\s\\\\/\"''])tintero(?:\\.py|-qwen4\\.ps1)(?:$|[\\s\"''])') } | \
            ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // Give Windows a brief moment to close the terminated server's TCP listener cleanly
        // before the immediate post-stop `status_json()` runs.
        std::thread::sleep(Duration::from_millis(250));
    }

    pub fn start(&mut self, model_id: Option<&str>) {
        if let Some(id) = model_id
            && !id.is_empty()
        {
            self.select(id);
        }
        self.stop();

        let Some(m) = self.selected_model().cloned() else {
            "No hay ningún modelo configurado en localAi.models.".clone_into(&mut self.last_error);
            return;
        };

        if let Some(ref model_path) = m.model
            && !Path::new(model_path).exists()
        {
            self.last_error = format!("No encuentro el GGUF: {model_path}");
            return;
        }

        let port = m.effective_port(self.cfg.port);
        self.last_port = port;
        self.last_error.clear();

        if m.engine == "tintero" {
            let t_dir = m
                .tintero_dir
                .as_deref()
                .map_or_else(|| PathBuf::from(r"C:\Users\akita\Documents\Proyectos\tintero"), PathBuf::from);
            let py_exe = t_dir.join(".venv").join("Scripts").join("python.exe");
            let cfg_rel = m
                .tintero_config
                .as_deref()
                .unwrap_or(r"docs\qwen4\rtx4070-12gb-dflash2.json");
            let cfg_abs = t_dir.join(cfg_rel);
            if !py_exe.exists() {
                self.last_error = format!("No encuentro Python de Tintero en {}", py_exe.display());
                return;
            }
            if !cfg_abs.exists() {
                self.last_error = format!("No encuentro la config de Tintero: {}", cfg_abs.display());
                return;
            }
            let mut cmd = Command::new(&py_exe);
            cmd.args(["tintero.py", "--config", cfg_rel, "--port", &port.to_string()])
                .current_dir(&t_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            for &(k, v) in TINTERO_NEON_ENV {
                cmd.env(k, v);
            }
            match cmd.spawn() {
                Ok(child) => {
                    info!(model = %m.id, port, "started Tintero local AI");
                    self.child = Some(child);
                }
                Err(err) => {
                    warn!(error = %err, "failed to spawn Tintero");
                    self.last_error = format!("Error al lanzar Tintero: {err}");
                }
            }
        } else {
            if !self.cfg.server_exe.exists() {
                self.last_error = format!(
                    "No encuentro llama-server.exe en {}",
                    self.cfg.server_exe.display()
                );
                return;
            }
            let Some(ref model_path) = m.model else {
                "Falta la ruta del modelo GGUF.".clone_into(&mut self.last_error);
                return;
            };
            let mut args = vec![
                "-m".to_owned(),
                model_path.clone(),
                "--host".to_owned(),
                self.cfg.host.clone(),
                "--port".to_owned(),
                port.to_string(),
                "--metrics".to_owned(),
                "--slots".to_owned(),
            ];
            if let Some(ref draft) = m.draft
                && Path::new(draft).exists()
            {
                args.push("--model-draft".to_owned());
                args.push(draft.clone());
            }
            args.extend(m.args.iter().cloned());

            let mut cmd = Command::new(&self.cfg.server_exe);
            cmd.args(&args)
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Some(parent) = self.cfg.server_exe.parent() {
                cmd.current_dir(parent);
            }
            match cmd.spawn() {
                Ok(child) => {
                    info!(model = %m.id, port, "started llama-server local AI");
                    self.child = Some(child);
                }
                Err(err) => {
                    warn!(error = %err, "failed to spawn llama-server");
                    self.last_error = format!("Error al lanzar llama-server: {err}");
                }
            }
        }
    }

    fn find_model_for_port(
        &self,
        port: u16,
        preferred_engine: Option<&str>,
        live_hint: Option<&str>,
    ) -> Option<LocalModelDef> {
        let sel = self.selected_model();
        let hint_lower = live_hint.map(str::to_ascii_lowercase);

        // If the live server reported a model/config name (e.g. "iq3" vs "q4"), prefer the matching preset.
        if let Some(ref hint) = hint_lower
            && let Some(m) = self.cfg.models.iter().find(|m| {
                m.effective_port(self.cfg.port) == port
                    && preferred_engine.is_none_or(|e| m.engine == e)
                    && ((hint.contains("iq3") && m.id.to_ascii_lowercase().contains("iq3"))
                        || (hint.contains("q4") && m.id.to_ascii_lowercase().contains("q4"))
                        || hint.contains(&m.id.to_ascii_lowercase()))
            })
        {
            return Some(m.clone());
        }

        if let Some(m) = sel
            && m.effective_port(self.cfg.port) == port
            && preferred_engine.is_none_or(|e| m.engine == e)
        {
            return Some(m.clone());
        }

        self.cfg
            .models
            .iter()
            .find(|m| {
                m.effective_port(self.cfg.port) == port
                    && preferred_engine.is_none_or(|e| m.engine == e)
            })
            .or_else(|| {
                self.cfg
                    .models
                    .iter()
                    .find(|m| m.effective_port(self.cfg.port) == port)
            })
            .cloned()
    }

    fn is_tintero_script_running(&mut self) -> bool {
        if let Some((at, running)) = self.script_probe_cache
            && at.elapsed() < Duration::from_secs(4)
        {
            return running;
        }
        let cmd = "$p = Get-CimInstance Win32_Process -Filter \"Name='python.exe' OR Name='pythonw.exe' OR Name='powershell.exe' OR Name='pwsh.exe'\" -ErrorAction SilentlyContinue | Where-Object { $_.ProcessId -ne $PID -and $_.CommandLine -and ($_.CommandLine -match '(?i)(?:^|[\\s\\\\/\"''])tintero(?:\\.py|-qwen4\\.ps1)(?:$|[\\s\"''])') } | Select-Object -First 1; if ($p) { '1' }";
        let running = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "1");
        self.script_probe_cache = Some((Instant::now(), running));
        running
    }

    fn resolve_live_model_name(
        &mut self,
        port: u16,
        health_resp: Option<&(u16, String)>,
        state: &str,
    ) -> Option<String> {
        if let Some((_, body)) = health_resp
            && let Some(name) = extract_model_name_from_json(body)
        {
            self.live_model_cache = Some((port, Instant::now(), name.clone()));
            return Some(name);
        }
        if let Some((cached_port, at, ref name)) = self.live_model_cache
            && cached_port == port
            && at.elapsed() < Duration::from_secs(15)
        {
            return Some(name.clone());
        }
        if state == "loaded"
            && let Some((200, body)) = http_get(&self.cfg.host, port, "/v1/models", 400)
            && let Some(name) = extract_model_name_from_v1_models(&body)
        {
            self.live_model_cache = Some((port, Instant::now(), name.clone()));
            return Some(name);
        }
        None
    }

    pub fn status_json(&mut self) -> Value {
        self.reap_child();
        let sel = self.selected_model().cloned();
        let sel_port = sel
            .as_ref()
            .map_or(self.cfg.port, |m| m.effective_port(self.cfg.port));

        let mut ports = vec![sel_port];
        for m in &self.cfg.models {
            let p = m.effective_port(self.cfg.port);
            if !ports.contains(&p) {
                ports.push(p);
            }
        }
        for p in [8085u16, 8080u16] {
            if !ports.contains(&p) {
                ports.push(p);
            }
        }

        let mut active_port = sel_port;
        let mut active_model = sel.clone();
        let mut health_resp = if is_tcp_port_listening_passive(sel_port) {
            http_get(&self.cfg.host, sel_port, "/health", 450)
        } else {
            None
        };
        let mut state = health_state(health_resp.as_ref());

        if state == "unloaded" {
            for &p in &ports {
                if p == sel_port || !is_tcp_port_listening_passive(p) {
                    continue;
                }
                let resp = http_get(&self.cfg.host, p, "/health", 400);
                let st = health_state(resp.as_ref());
                if st != "unloaded" {
                    active_port = p;
                    state = st;
                    health_resp = resp;
                    active_model = self.find_model_for_port(
                        p,
                        if p == 8085 { Some("tintero") } else { None },
                        None,
                    );
                    break;
                }
            }
        }

        if state == "unloaded" {
            if self.child.is_some() {
                state = "loading";
            } else {
                let proc_hint = detect_local_ai_process_hint();
                if proc_hint.tintero_exe
                    || (proc_hint.has_script_host && self.is_tintero_script_running())
                {
                    state = "loading";
                    active_port = 8085;
                    active_model = self.find_model_for_port(8085, Some("tintero"), None);
                } else if proc_hint.llama_server_exe {
                    state = "loading";
                    active_port = 8080;
                    active_model = self.find_model_for_port(8080, Some("llama-cpp"), None);
                } else if !self.last_error.is_empty() {
                    state = "error";
                }
            }
        } else {
            self.script_probe_cache = None;
        }

        if self.last_port != 0 && self.last_port != active_port {
            self.prev = None;
            self.last = LastRates::default();
            self.live_model_cache = None;
        }
        self.last_port = active_port;

        let live_model_name = if state == "loaded" || state == "loading" {
            self.resolve_live_model_name(active_port, health_resp.as_ref(), state)
        } else {
            None
        };
        if state != "unloaded"
            && let Some(ref hint_name) = live_model_name
            && let Some(matched) = self.find_model_for_port(
                active_port,
                if active_port == 8085 { Some("tintero") } else { None },
                Some(hint_name),
            )
        {
            active_model = Some(matched);
        }

        let active_engine = active_model.as_ref().map_or_else(
            || if active_port == 8085 { "tintero" } else { "llama-cpp" },
            |m| m.engine.as_str(),
        );

        let mut prefill_tok_s = 0.0f64;
        let mut gen_tok_s = 0.0f64;
        let mut prompt_tok = 0u64;
        let mut gen_tok = 0u64;
        let mut reused_tok = 0u64;
        let mut processing = false;
        let mut prefill_active = false;

        if state == "loaded" {
            let mut metrics = ParsedMetrics::default();
            if let Some((_, ref hbody)) = health_resp {
                metrics.merge(parse_metrics_body(hbody));
            }

            // Query `/metrics` first (supported by both Tintero :8085 and llama-server :8080,
            // in Prometheus or JSON format), and fall back to `/metrics/prometheus` if needed.
            if let Some((200, body)) = http_get(&self.cfg.host, active_port, "/metrics", 700) {
                metrics.merge(parse_metrics_body(&body));
            }
            if !metrics.has_rate_or_counter()
                && let Some((200, body)) =
                    http_get(&self.cfg.host, active_port, "/metrics/prometheus", 700)
            {
                metrics.merge(parse_metrics_body(&body));
            }

            let mut dp = 0u64;
            let mut dg = 0u64;

            if metrics.has_any {
                prompt_tok = metrics.prompt_tok.unwrap_or(0);
                gen_tok = metrics.gen_tok.unwrap_or(0);
                reused_tok = metrics.reused_tok.unwrap_or(0);
                let p_sec = metrics.prompt_sec.unwrap_or(0.0);
                let g_sec = metrics.gen_sec.unwrap_or(0.0);
                let inst_p = metrics.inst_prefill_tok_s.unwrap_or(0.0);
                let inst_g = metrics.inst_gen_tok_s.unwrap_or(0.0);

                // Reset baseline cleanly if the server restarted and counters dropped.
                if let Some(prev) = &self.prev
                    && (prompt_tok < prev.prompt_tok || gen_tok < prev.gen_tok)
                {
                    self.prev = None;
                    self.last = LastRates::default();
                }

                if let Some(prev) = &self.prev {
                    dp = prompt_tok.saturating_sub(prev.prompt_tok);
                    let dps = p_sec - prev.prompt_sec;
                    dg = gen_tok.saturating_sub(prev.gen_tok);
                    let dgs = g_sec - prev.gen_sec;
                    prefill_tok_s = if dps > 0.005 && dp > 0 {
                        dp as f64 / dps
                    } else if inst_p > 0.0 {
                        inst_p
                    } else if p_sec > 0.0 && prompt_tok > 0 {
                        prompt_tok as f64 / p_sec
                    } else {
                        0.0
                    };
                    gen_tok_s = if dgs > 0.005 && dg > 0 {
                        dg as f64 / dgs
                    } else if inst_g > 0.0 {
                        inst_g
                    } else if g_sec > 0.0 && gen_tok > 0 {
                        gen_tok as f64 / g_sec
                    } else {
                        0.0
                    };
                } else {
                    prefill_tok_s = if inst_p > 0.0 {
                        inst_p
                    } else if p_sec > 0.0 && prompt_tok > 0 {
                        prompt_tok as f64 / p_sec
                    } else {
                        0.0
                    };
                    gen_tok_s = if inst_g > 0.0 {
                        inst_g
                    } else if g_sec > 0.0 && gen_tok > 0 {
                        gen_tok as f64 / g_sec
                    } else {
                        0.0
                    };
                }
                self.prev = Some(MetricsPrev {
                    prompt_tok,
                    prompt_sec: p_sec,
                    gen_tok,
                    gen_sec: g_sec,
                });

                if metrics.is_processing == Some(true)
                    || metrics.active_requests.unwrap_or(0) > 0
                    || dp > 0
                    || dg > 0
                {
                    processing = true;
                }
                if metrics.prefill_active == Some(true) || (dp > 0 && dg == 0) {
                    prefill_active = true;
                }
            }

            if let Some((200, body)) = http_get(&self.cfg.host, active_port, "/slots", 450)
                && let Ok(Value::Array(slots)) = serde_json::from_str::<Value>(&body)
            {
                let sl = slots
                    .iter()
                    .find(|x| x.get("is_processing").and_then(Value::as_bool) == Some(true))
                    .or_else(|| slots.first());
                if let Some(sl) = sl {
                    if sl
                        .get("is_processing")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                    {
                        processing = true;
                    }
                    if let Some(t) = sl.get("timings") {
                        if prefill_tok_s == 0.0
                            && let Some(v) = t.get("prompt_per_second").and_then(Value::as_f64)
                        {
                            prefill_tok_s = v;
                        }
                        if gen_tok_s == 0.0
                            && let Some(v) = t.get("predicted_per_second").and_then(Value::as_f64)
                        {
                            gen_tok_s = v;
                        }
                    }
                }
            }

            if prefill_tok_s > 0.0 {
                self.last.prefill_tok_s = prefill_tok_s;
            }
            if gen_tok_s > 0.0 {
                self.last.gen_tok_s = gen_tok_s;
            }
            if prompt_tok > 0 {
                self.last.prompt_tok = prompt_tok;
            }
            if reused_tok > 0 {
                self.last.reused_tok = reused_tok;
            }
            if gen_tok > 0 {
                self.last.gen_tok = gen_tok;
            }

            if prefill_tok_s == 0.0 && !processing {
                prefill_tok_s = self.last.prefill_tok_s;
            }
            if gen_tok_s == 0.0 && !processing {
                gen_tok_s = self.last.gen_tok_s;
            }
            if prompt_tok == 0 {
                prompt_tok = self.last.prompt_tok;
            }
            if reused_tok == 0 {
                reused_tok = self.last.reused_tok;
            }
            if gen_tok == 0 {
                gen_tok = self.last.gen_tok;
            }

            let push_prefill = processing
                && (prefill_active || dp > 0 || metrics.inst_prefill_tok_s.unwrap_or(0.0) > 0.0);
            let push_gen = processing
                && (dg > 0 || metrics.inst_gen_tok_s.unwrap_or(0.0) > 0.0 || !prefill_active);
            self.hist_prefill.push_back(if push_prefill {
                (prefill_tok_s * 10.0).round() / 10.0
            } else {
                0.0
            });
            self.hist_gen.push_back(if push_gen {
                (gen_tok_s * 10.0).round() / 10.0
            } else {
                0.0
            });
            while self.hist_prefill.len() > 24 {
                self.hist_prefill.pop_front();
            }
            while self.hist_gen.len() > 24 {
                self.hist_gen.pop_front();
            }
        } else if state == "unloaded" {
            self.prev = None;
            self.last = LastRates::default();
            self.live_model_cache = None;
        }

        let gpu = self.read_gpu_vram();
        let models_json: Vec<Value> = self
            .cfg
            .models
            .iter()
            .map(|m| {
                let exists = m
                    .model
                    .as_deref()
                    .is_some_and(|p| Path::new(p).exists());
                json!({
                    "id": m.id,
                    "name": m.name,
                    "engine": m.engine,
                    "port": m.effective_port(self.cfg.port),
                    "exists": exists
                })
            })
            .collect();

        let active_name = active_model.as_ref().map_or_else(
            || {
                live_model_name.clone().unwrap_or_else(|| {
                    if active_engine == "tintero" {
                        "Tintero".to_owned()
                    } else {
                        "llama-server".to_owned()
                    }
                })
            },
            |m| m.name.clone(),
        );
        let active_id = active_model
            .as_ref()
            .map_or_else(String::new, |m| m.id.clone());

        json!({
            "state": state,
            "engine": active_engine,
            "port": active_port,
            "processing": processing,
            "prefillActive": prefill_active,
            "error": if state == "error" { self.last_error.as_str() } else { "" },
            "selected": self.cfg.selected,
            "activeId": active_id,
            "models": models_json,
            "activeName": active_name,
            "apiDisplay": format!("{}:{active_port}/v1", self.cfg.host),
            "apiUrl": format!("http://{}:{active_port}/v1", self.cfg.host),
            "gpu": gpu,
            "prefill": {
                "tokS": (prefill_tok_s * 10.0).round() / 10.0,
                "total": prompt_tok,
                "reused": reused_tok,
                "history": self.hist_prefill.iter().copied().collect::<Vec<f64>>()
            },
            "gen": {
                "tokS": (gen_tok_s * 10.0).round() / 10.0,
                "total": gen_tok,
                "history": self.hist_gen.iter().copied().collect::<Vec<f64>>()
            }
        })
    }

    fn read_gpu_vram(&mut self) -> Value {
        if let Some((t, ref val)) = self.gpu_cache
            && t.elapsed() < Duration::from_secs(5)
        {
            return val.clone();
        }
        let out = Command::new("nvidia-smi")
            .args([
                "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
                "--format=csv,noheader,nounits",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(output) = out
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(first) = text.lines().next() {
                let parts: Vec<&str> = first.split(',').map(str::trim).collect();
                if parts.len() >= 5
                    && let (Ok(used), Ok(total)) =
                        (parts[3].parse::<f64>(), parts[4].parse::<f64>())
                {
                    let util = parts[1].parse::<f64>().ok().map(|v| v.round() as i64);
                    let temp = parts[2].parse::<f64>().ok().map(|v| v.round() as i64);
                    let val = json!({
                        "name": parts[0],
                        "util": util,
                        "temp": temp,
                        "usedGb": ((used / 1024.0) * 10.0).round() / 10.0,
                        "totalGb": ((total / 1024.0) * 10.0).round() / 10.0
                    });
                    self.gpu_cache = Some((Instant::now(), val.clone()));
                    return val;
                }
            }
        }
        self.gpu_cache
            .as_ref()
            .map_or(Value::Null, |(_, v)| v.clone())
    }
}

impl Drop for LocalAiManager {
    fn drop(&mut self) {
        // Intentionally do NOT kill a running local AI server when akita-shell exits or restarts;
        // the user can unload it explicitly from the Local AI tab.
        let _ = self.child.take();
    }
}

#[derive(Default)]
struct ParsedMetrics {
    has_any: bool,
    prompt_tok: Option<u64>,
    gen_tok: Option<u64>,
    reused_tok: Option<u64>,
    prompt_sec: Option<f64>,
    gen_sec: Option<f64>,
    inst_prefill_tok_s: Option<f64>,
    inst_gen_tok_s: Option<f64>,
    active_requests: Option<u64>,
    is_processing: Option<bool>,
    prefill_active: Option<bool>,
}

impl ParsedMetrics {
    fn has_rate_or_counter(&self) -> bool {
        self.prompt_tok.is_some()
            || self.gen_tok.is_some()
            || self.inst_prefill_tok_s.is_some()
            || self.inst_gen_tok_s.is_some()
    }

    fn merge(&mut self, other: Self) {
        if other.has_any {
            self.has_any = true;
        }
        if self.prompt_tok.is_none() {
            self.prompt_tok = other.prompt_tok;
        }
        if self.gen_tok.is_none() {
            self.gen_tok = other.gen_tok;
        }
        if self.reused_tok.is_none() {
            self.reused_tok = other.reused_tok;
        }
        if self.prompt_sec.is_none() {
            self.prompt_sec = other.prompt_sec;
        }
        if self.gen_sec.is_none() {
            self.gen_sec = other.gen_sec;
        }
        if self.inst_prefill_tok_s.is_none() {
            self.inst_prefill_tok_s = other.inst_prefill_tok_s;
        }
        if self.inst_gen_tok_s.is_none() {
            self.inst_gen_tok_s = other.inst_gen_tok_s;
        }
        if self.active_requests.is_none() {
            self.active_requests = other.active_requests;
        }
        if self.is_processing.is_none() {
            self.is_processing = other.is_processing;
        }
        if self.prefill_active.is_none() {
            self.prefill_active = other.prefill_active;
        }
    }
}

fn http_get(host: &str, port: u16, path: &str, timeout_ms: u64) -> Option<(u16, String)> {
    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = connect_loopback(host, port, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: */*\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut raw = Vec::with_capacity(4096);
    let mut buf = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: Option<usize> = None;
    let mut is_chunked = false;

    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    header_end = Some(pos);
                    if let Ok(hdr_str) = std::str::from_utf8(&raw[..pos]) {
                        for line in hdr_str.lines().skip(1) {
                            if let Some((k, v)) = line.split_once(':') {
                                let kl = k.trim().to_ascii_lowercase();
                                let vl = v.trim().to_ascii_lowercase();
                                if kl == "content-length" {
                                    content_length = vl.parse::<usize>().ok();
                                } else if kl == "transfer-encoding" && vl.contains("chunked") {
                                    is_chunked = true;
                                }
                            }
                        }
                    }
                }
                if let Some(end) = header_end {
                    let body_bytes = &raw[end + 4..];
                    if let Some(cl) = content_length
                        && body_bytes.len() >= cl
                    {
                        break;
                    }
                    if is_chunked
                        && (body_bytes.ends_with(b"\r\n0\r\n\r\n")
                            || body_bytes == b"0\r\n\r\n")
                    {
                        break;
                    }
                }
                if raw.len() >= 1024 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let end = header_end?;
    let hdr = std::str::from_utf8(&raw[..end]).ok()?;
    let code = hdr
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body_raw = &raw[end + 4..];
    let body_slice = if let Some(cl) = content_length {
        &body_raw[..body_raw.len().min(cl)]
    } else {
        body_raw
    };
    let body = if is_chunked {
        decode_chunked_body(body_slice)
    } else {
        String::from_utf8_lossy(body_slice).into_owned()
    };
    Some((code, body))
}

fn connect_loopback(host: &str, port: u16, timeout: Duration) -> Option<TcpStream> {
    if let Ok(addr) = format!("{host}:{port}").parse::<SocketAddr>()
        && let Ok(stream) = TcpStream::connect_timeout(&addr, timeout)
    {
        return Some(stream);
    }
    if host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost") {
        if let Ok(v6) = format!("[::1]:{port}").parse::<SocketAddr>()
            && let Ok(stream) = TcpStream::connect_timeout(&v6, timeout)
        {
            return Some(stream);
        }
        if host != "127.0.0.1"
            && let Ok(v4) = format!("127.0.0.1:{port}").parse::<SocketAddr>()
            && let Ok(stream) = TcpStream::connect_timeout(&v4, timeout)
        {
            return Some(stream);
        }
    }
    None
}

fn decode_chunked_body(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        let Some(rel_crlf) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[i..i + rel_crlf]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        i += rel_crlf + 2;
        if chunk_len == 0 {
            break;
        }
        let end = i.saturating_add(chunk_len).min(raw.len());
        out.extend_from_slice(&raw[i..end]);
        i = end;
        if i + 2 <= raw.len() && &raw[i..i + 2] == b"\r\n" {
            i += 2;
        }
    }
    if out.is_empty() {
        String::from_utf8_lossy(raw).into_owned()
    } else {
        String::from_utf8_lossy(&out).into_owned()
    }
}

fn health_state(health: Option<&(u16, String)>) -> &'static str {
    let Some((status, body)) = health else {
        return "unloaded";
    };
    if *status == 0 {
        return "unloaded";
    }
    if let Ok(j) = serde_json::from_str::<Value>(body) {
        if j.get("unloaded").and_then(Value::as_bool) == Some(true)
            || j.get("model_loaded").and_then(Value::as_bool) == Some(false)
        {
            return "unloaded";
        }
        let status_str = j
            .get("status")
            .or_else(|| j.get("state"))
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if status_str == "unloaded" || status_str == "stopped" {
            return "unloaded";
        }
        if status_str.contains("no slot") || status_str == "busy" {
            return "loaded";
        }
        if status_str.contains("load")
            || status_str.contains("start")
            || status_str.contains("init")
            || j.get("loading").and_then(Value::as_bool) == Some(true)
            || j.get("ready").and_then(Value::as_bool) == Some(false)
        {
            return "loading";
        }
        if *status == 503 {
            return "loading";
        }
        if (200..300).contains(status) {
            return "loaded";
        }
        return "unloaded";
    }
    if *status == 503 {
        return "loading";
    }
    if (200..300).contains(status) {
        return "loaded";
    }
    "unloaded"
}

fn extract_model_name_from_json(body: &str) -> Option<String> {
    let j = serde_json::from_str::<Value>(body).ok()?;
    for key in ["model_name", "modelName", "active_model", "alias", "model", "preset"] {
        if let Some(s) = j.get(key).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return Some(clean_model_label(s));
        }
    }
    None
}

fn extract_model_name_from_v1_models(body: &str) -> Option<String> {
    let j = serde_json::from_str::<Value>(body).ok()?;
    let id = j
        .get("data")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|m| m.get("id").or_else(|| m.get("name")))
        .and_then(Value::as_str)?;
    if id.trim().is_empty() {
        return None;
    }
    Some(clean_model_label(id))
}

fn clean_model_label(raw: &str) -> String {
    let trimmed = raw.trim();
    let leaf = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed);
    leaf.strip_suffix(".gguf")
        .or_else(|| leaf.strip_suffix(".GGUF"))
        .unwrap_or(leaf)
        .to_owned()
}

fn parse_metrics_body(txt: &str) -> ParsedMetrics {
    let trimmed = txt.trim();
    if trimmed.is_empty() {
        return ParsedMetrics::default();
    }
    if trimmed.starts_with('{')
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        return parse_json_metrics(&val);
    }
    parse_prometheus_body(trimmed)
}

fn json_f64(v: &Value, keys: &[&str]) -> Option<f64> {
    for &k in keys {
        if let Some(n) = v.get(k).and_then(Value::as_f64)
            && n.is_finite()
        {
            return Some(n);
        }
    }
    None
}

fn json_u64(v: &Value, keys: &[&str]) -> Option<u64> {
    for &k in keys {
        if let Some(n) = v.get(k).and_then(Value::as_u64) {
            return Some(n);
        }
        if let Some(f) = v.get(k).and_then(Value::as_f64)
            && f.is_finite()
            && f >= 0.0
        {
            return Some(f.round() as u64);
        }
    }
    None
}

fn parse_json_metrics(j: &Value) -> ParsedMetrics {
    let mut out = ParsedMetrics::default();
    let prefill_obj = j.get("prefill").or_else(|| j.get("prompt"));
    let gen_obj = j
        .get("gen")
        .or_else(|| j.get("decode"))
        .or_else(|| j.get("generation"));
    let timings_obj = j.get("timings").or_else(|| j.get("last_timings"));
    let stats_obj = j.get("stats").or_else(|| j.get("metrics"));

    out.inst_prefill_tok_s = json_f64(
        j,
        &[
            "prefill_tok_s",
            "prefillTokS",
            "prefill_tps",
            "prompt_tok_s",
            "prompt_tokens_per_second",
            "prompt_tokens_seconds",
            "prompt_per_second",
        ],
    )
    .or_else(|| {
        prefill_obj.and_then(|o| json_f64(o, &["tokS", "tok_s", "tps", "tokens_per_second", "rate"]))
    })
    .or_else(|| timings_obj.and_then(|o| json_f64(o, &["prompt_per_second", "prefill_tok_s"])))
    .or_else(|| {
        stats_obj.and_then(|o| {
            json_f64(
                o,
                &[
                    "prefill_tok_s",
                    "prompt_tokens_per_second",
                    "prompt_per_second",
                ],
            )
        })
    });

    out.inst_gen_tok_s = json_f64(
        j,
        &[
            "decode_tok_s",
            "decodeTokS",
            "decode_tps",
            "gen_tok_s",
            "genTokS",
            "tokens_per_sec",
            "tokens_per_second",
            "tok_s",
            "tps",
            "predicted_tokens_per_second",
            "predicted_tokens_seconds",
            "predicted_per_second",
        ],
    )
    .or_else(|| {
        gen_obj.and_then(|o| json_f64(o, &["tokS", "tok_s", "tps", "tokens_per_second", "rate"]))
    })
    .or_else(|| {
        timings_obj.and_then(|o| {
            json_f64(
                o,
                &["predicted_per_second", "decode_tok_s", "gen_tok_s"],
            )
        })
    })
    .or_else(|| {
        stats_obj.and_then(|o| {
            json_f64(
                o,
                &[
                    "decode_tok_s",
                    "gen_tok_s",
                    "tokens_per_sec",
                    "predicted_per_second",
                ],
            )
        })
    });

    out.prompt_tok = json_u64(
        j,
        &[
            "prompt_tokens_total",
            "prompt_tokens",
            "prefill_tokens_total",
            "prefill_tokens",
        ],
    )
    .or_else(|| prefill_obj.and_then(|o| json_u64(o, &["total", "tokens", "prompt_tokens"])))
    .or_else(|| stats_obj.and_then(|o| json_u64(o, &["prompt_tokens_total", "prompt_tokens"])));

    out.gen_tok = json_u64(
        j,
        &[
            "predicted_tokens_total",
            "generated_tokens_total",
            "decode_tokens_total",
            "gen_tokens_total",
            "gen_tokens",
            "decode_tokens",
            "output_tokens_total",
        ],
    )
    .or_else(|| gen_obj.and_then(|o| json_u64(o, &["total", "tokens", "generated_tokens"])))
    .or_else(|| {
        stats_obj.and_then(|o| {
            json_u64(
                o,
                &[
                    "predicted_tokens_total",
                    "generated_tokens_total",
                    "decode_tokens_total",
                ],
            )
        })
    });

    out.reused_tok = json_u64(
        j,
        &[
            "prompt_tokens_cached_total",
            "cached_tokens_total",
            "prefix_cache_hits_total",
            "reused_tokens",
            "reused",
            "cache_hit_tokens",
        ],
    )
    .or_else(|| prefill_obj.and_then(|o| json_u64(o, &["reused", "cached", "cache_hits"])))
    .or_else(|| {
        stats_obj.and_then(|o| {
            json_u64(
                o,
                &["prompt_tokens_cached_total", "cached_tokens_total", "reused_tokens"],
            )
        })
    });

    out.prompt_sec = json_f64(
        j,
        &["prompt_seconds_total", "prefill_seconds_total", "prompt_sec"],
    )
    .or_else(|| stats_obj.and_then(|o| json_f64(o, &["prompt_seconds_total", "prefill_seconds_total"])));

    out.gen_sec = json_f64(
        j,
        &[
            "predicted_seconds_total",
            "decode_seconds_total",
            "generation_seconds_total",
            "gen_seconds_total",
            "gen_sec",
        ],
    )
    .or_else(|| {
        stats_obj.and_then(|o| json_f64(o, &["predicted_seconds_total", "decode_seconds_total"]))
    });

    out.active_requests = json_u64(
        j,
        &[
            "requests_processing",
            "active_requests",
            "in_flight_requests",
            "inflight_requests",
            "active_slots",
        ],
    )
    .or_else(|| {
        stats_obj.and_then(|o| json_u64(o, &["requests_processing", "active_requests"]))
    });

    out.is_processing = j
        .get("is_processing")
        .or_else(|| j.get("processing"))
        .or_else(|| j.get("busy"))
        .or_else(|| j.get("generating"))
        .and_then(Value::as_bool);

    if let Some(phase) = j
        .get("phase")
        .or_else(|| j.get("stage"))
        .and_then(Value::as_str)
    {
        let pl = phase.to_ascii_lowercase();
        if pl.contains("prefill") || pl.contains("prompt") {
            out.prefill_active = Some(true);
            out.is_processing = Some(true);
        } else if pl.contains("decode") || pl.contains("gen") {
            out.prefill_active = Some(false);
            out.is_processing = Some(true);
        }
    }

    out.has_any = out.has_rate_or_counter()
        || out.reused_tok.is_some()
        || out.active_requests.is_some()
        || out.is_processing.is_some();
    out
}

fn prom_get(m: &std::collections::HashMap<String, f64>, keys: &[&str]) -> Option<f64> {
    for &k in keys {
        if let Some(&v) = m.get(k)
            && v.is_finite()
        {
            return Some(v);
        }
    }
    None
}

fn parse_prometheus_body(txt: &str) -> ParsedMetrics {
    let m = parse_prometheus(txt);
    if m.is_empty() {
        return ParsedMetrics::default();
    }
    let mut out = ParsedMetrics {
        has_any: true,
        prompt_tok: prom_get(
            &m,
            &[
                "llamacpp:prompt_tokens_total",
                "llama_prompt_tokens_total",
                "tintero:prompt_tokens_total",
                "tintero_prompt_tokens_total",
                "tintero:prefill_tokens_total",
                "tintero_prefill_tokens_total",
            ],
        )
        .map(|v| v.max(0.0).round() as u64),
        gen_tok: prom_get(
            &m,
            &[
                "llamacpp:predicted_tokens_total",
                "llamacpp:tokens_predicted_total",
                "llama_predicted_tokens_total",
                "tintero:predicted_tokens_total",
                "tintero_predicted_tokens_total",
                "tintero:generated_tokens_total",
                "tintero_generated_tokens_total",
                "tintero:decode_tokens_total",
                "tintero_decode_tokens_total",
            ],
        )
        .map(|v| v.max(0.0).round() as u64),
        reused_tok: prom_get(
            &m,
            &[
                "llamacpp:prompt_tokens_cached_total",
                "llamacpp:cache_hit_tokens",
                "llamacpp:n_cache_hit_tokens",
                "tintero:prompt_tokens_cached_total",
                "tintero_prompt_tokens_cached_total",
                "tintero:cached_tokens_total",
                "tintero_cached_tokens_total",
                "tintero:prefix_cache_hits_total",
                "tintero_prefix_cache_hits_total",
            ],
        )
        .map(|v| v.max(0.0).round() as u64),
        prompt_sec: prom_get(
            &m,
            &[
                "llamacpp:prompt_seconds_total",
                "llama_prompt_seconds_total",
                "tintero:prompt_seconds_total",
                "tintero_prompt_seconds_total",
                "tintero:prefill_seconds_total",
                "tintero_prefill_seconds_total",
            ],
        ),
        gen_sec: prom_get(
            &m,
            &[
                "llamacpp:predicted_seconds_total",
                "llamacpp:tokens_predicted_seconds_total",
                "llama_predicted_seconds_total",
                "tintero:predicted_seconds_total",
                "tintero_predicted_seconds_total",
                "tintero:decode_seconds_total",
                "tintero_decode_seconds_total",
            ],
        ),
        inst_prefill_tok_s: prom_get(
            &m,
            &[
                "llamacpp:prompt_tokens_seconds",
                "llama_prompt_tokens_seconds",
                "tintero:prompt_tokens_seconds",
                "tintero_prompt_tokens_seconds",
                "tintero:prefill_tokens_per_second",
                "tintero_prefill_tokens_per_second",
                "tintero:prefill_tok_s",
                "tintero_prefill_tok_s",
            ],
        ),
        inst_gen_tok_s: prom_get(
            &m,
            &[
                "llamacpp:predicted_tokens_seconds",
                "llama_predicted_tokens_seconds",
                "tintero:predicted_tokens_seconds",
                "tintero_predicted_tokens_seconds",
                "tintero:decode_tokens_per_second",
                "tintero_decode_tokens_per_second",
                "tintero:decode_tok_s",
                "tintero_decode_tok_s",
                "tintero:gen_tok_s",
                "tintero_gen_tok_s",
                "tokens_per_sec",
            ],
        ),
        active_requests: prom_get(
            &m,
            &[
                "llamacpp:requests_processing",
                "llama_requests_processing",
                "llamacpp:slots_active",
                "tintero:requests_processing",
                "tintero_requests_processing",
                "tintero:active_requests",
                "tintero_active_requests",
                "tintero:inflight_requests",
                "tintero_inflight_requests",
            ],
        )
        .map(|v| v.max(0.0).round() as u64),
        is_processing: None,
        prefill_active: None,
    };
    if out.active_requests.unwrap_or(0) > 0 {
        out.is_processing = Some(true);
    }
    out
}

fn parse_prometheus(txt: &str) -> std::collections::HashMap<String, f64> {
    let mut out = std::collections::HashMap::new();
    for line in txt.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(metric) = parts.next() else {
            continue;
        };
        let Some(val_str) = parts.next() else {
            continue;
        };
        let name = metric.split('{').next().unwrap_or(metric);
        if let Ok(v) = val_str.parse::<f64>()
            && v.is_finite()
        {
            *out.entry(name.to_owned()).or_insert(0.0) += v;
        }
    }
    out
}
