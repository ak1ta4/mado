//! Native Local AI process & telemetry manager matching `akita-notch` (`Tintero` + `llama-server`).

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use akita_ai_runtime::local_controller::is_tcp_port_listening_passive;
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
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let cmd = "Get-Process -Name 'llama-server','tintero' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue; Get-CimInstance Win32_Process -Filter \"Name='python.exe'\" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like '*tintero.py*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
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
        for p in [8080u16, 8085u16] {
            if !ports.contains(&p) {
                ports.push(p);
            }
        }

        let mut active_port = sel_port;
        let mut active_model = sel.clone();
        let mut state = if is_tcp_port_listening_passive(sel_port) {
            health_state(http_get(&self.cfg.host, sel_port, "/health", 450).as_ref())
        } else {
            "unloaded"
        };

        if state == "unloaded" {
            for &p in &ports {
                if p == sel_port || !is_tcp_port_listening_passive(p) {
                    continue;
                }
                let st = health_state(http_get(&self.cfg.host, p, "/health", 400).as_ref());
                if st != "unloaded" {
                    active_port = p;
                    state = st;
                    if let Some(m) = self
                        .cfg
                        .models
                        .iter()
                        .find(|m| m.effective_port(self.cfg.port) == p)
                    {
                        active_model = Some(m.clone());
                    }
                    break;
                }
            }
        }

        if state == "unloaded" {
            if self.child.is_some() {
                state = "loading";
            } else if !self.last_error.is_empty() {
                state = "error";
            }
        }

        if self.last_port != 0 && self.last_port != active_port {
            self.prev = None;
        }
        self.last_port = active_port;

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

        if state == "loaded" {
            let met_path = if active_engine == "tintero" {
                "/metrics/prometheus"
            } else {
                "/metrics"
            };
            if let Some((200, body)) = http_get(&self.cfg.host, active_port, met_path, 700) {
                let m = parse_prometheus(&body);
                prompt_tok = m
                    .get("llamacpp:prompt_tokens_total")
                    .copied()
                    .unwrap_or(0.0)
                    .round() as u64;
                gen_tok = m
                    .get("llamacpp:predicted_tokens_total")
                    .or_else(|| m.get("llamacpp:tokens_predicted_total"))
                    .copied()
                    .unwrap_or(0.0)
                    .round() as u64;
                reused_tok = m
                    .get("llamacpp:prompt_tokens_cached_total")
                    .copied()
                    .unwrap_or(0.0)
                    .round() as u64;
                let p_sec = m
                    .get("llamacpp:prompt_seconds_total")
                    .copied()
                    .unwrap_or(0.0);
                let g_sec = m
                    .get("llamacpp:predicted_seconds_total")
                    .or_else(|| m.get("llamacpp:tokens_predicted_seconds_total"))
                    .copied()
                    .unwrap_or(0.0);
                let inst_p = m
                    .get("llamacpp:prompt_tokens_seconds")
                    .copied()
                    .unwrap_or(0.0);
                let inst_g = m
                    .get("llamacpp:predicted_tokens_seconds")
                    .copied()
                    .unwrap_or(0.0);

                if let Some(prev) = &self.prev {
                    let dp = prompt_tok.saturating_sub(prev.prompt_tok);
                    let dps = p_sec - prev.prompt_sec;
                    let dg = gen_tok.saturating_sub(prev.gen_tok);
                    let dgs = g_sec - prev.gen_sec;
                    prefill_tok_s = if dps > 0.01 && dp > 0 {
                        dp as f64 / dps
                    } else if inst_p > 0.0 {
                        inst_p
                    } else if p_sec > 0.0 {
                        prompt_tok as f64 / p_sec
                    } else {
                        0.0
                    };
                    gen_tok_s = if dgs > 0.01 && dg > 0 {
                        dg as f64 / dgs
                    } else if inst_g > 0.0 {
                        inst_g
                    } else if g_sec > 0.0 {
                        gen_tok as f64 / g_sec
                    } else {
                        0.0
                    };
                } else {
                    prefill_tok_s = if inst_p > 0.0 {
                        inst_p
                    } else if p_sec > 0.0 {
                        prompt_tok as f64 / p_sec
                    } else {
                        0.0
                    };
                    gen_tok_s = if inst_g > 0.0 {
                        inst_g
                    } else if g_sec > 0.0 {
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
            }

            if let Some((200, body)) = http_get(&self.cfg.host, active_port, "/slots", 700)
                && let Ok(Value::Array(slots)) = serde_json::from_str::<Value>(&body)
            {
                let sl = slots
                    .iter()
                    .find(|x| x.get("is_processing").and_then(Value::as_bool) == Some(true))
                    .or_else(|| slots.first());
                if let Some(sl) = sl {
                    processing = sl
                        .get("is_processing")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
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

            self.hist_prefill.push_back(if processing {
                (prefill_tok_s * 10.0).round() / 10.0
            } else {
                0.0
            });
            self.hist_gen.push_back(if processing {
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

        let active_name = active_model
            .as_ref()
            .map_or_else(|| "Qwen4".to_owned(), |m| m.name.clone());
        let active_id = active_model
            .as_ref()
            .map_or_else(String::new, |m| m.id.clone());

        json!({
            "state": state,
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

fn http_get(host: &str, port: u16, path: &str, timeout_ms: u64) -> Option<(u16, String)> {
    let addr: SocketAddr = format!("{host}:{port}").parse().ok()?;
    let timeout = Duration::from_millis(timeout_ms);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let hdr = std::str::from_utf8(&raw[..end]).ok()?;
    let code = hdr
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let body = String::from_utf8_lossy(&raw[end + 4..]).into_owned();
    Some((code, body))
}

fn health_state(health: Option<&(u16, String)>) -> &'static str {
    let Some((status, body)) = health else {
        return "unloaded";
    };
    if let Ok(j) = serde_json::from_str::<Value>(body) {
        if j.get("unloaded").and_then(Value::as_bool) == Some(true) {
            return "unloaded";
        }
        if *status == 503 || j.get("ready").and_then(Value::as_bool) == Some(false) {
            return "loading";
        }
    } else if *status == 503 {
        return "loading";
    }
    "loaded"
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
        if let Ok(v) = val_str.parse::<f64>() {
            *out.entry(name.to_owned()).or_insert(0.0) += v;
        }
    }
    out
}
