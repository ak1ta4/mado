//! Windows Start Menu, Steam library, built-in actions, and frecency-backed search index.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use akita_core::state::SearchResultItem;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::debug;

use crate::calc::try_eval_query;
use crate::fuzzy::{frecency_weight, fuzzy_score};

/// Errors produced by search index persistence or scanning.
#[derive(Debug, Error)]
pub enum SearchError {
    /// Filesystem I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization/deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// A single launchable item or shell action in the search index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEntry {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub category: String,
    pub exec_target: String,
    pub launch_count: u32,
    pub last_used_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FrecencyRecord {
    launch_count: u32,
    last_used_unix: u64,
}

/// In-memory launcher index combining apps, Steam games, shell actions, calculator, and frecency.
#[derive(Debug, Clone, Default)]
pub struct SearchIndex {
    entries: Vec<SearchEntry>,
    frecency: HashMap<String, FrecencyRecord>,
}

impl SearchIndex {
    /// Creates a new `SearchIndex` pre-populated with built-in `akita-shell` actions.
    #[must_use]
    pub fn new() -> Self {
        let mut index = Self::default();
        index.add_builtin_actions();
        index
    }

    /// Returns all indexed entries.
    #[must_use]
    pub fn entries(&self) -> &[SearchEntry] {
        &self.entries
    }

    /// Inserts or updates an entry, preserving any stored frecency stats for its `id`.
    pub fn upsert_entry(&mut self, mut entry: SearchEntry) {
        if let Some(rec) = self.frecency.get(&entry.id) {
            entry.launch_count = entry.launch_count.max(rec.launch_count);
            entry.last_used_unix = entry.last_used_unix.max(rec.last_used_unix);
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.id == entry.id) {
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
    }

    /// Registers the built-in system and shell actions.
    pub fn add_builtin_actions(&mut self) {
        let builtins = [
            (
                "action:theme:oriel",
                "Switch Theme: Oriel",
                "Apply the Oriel light/glass theme",
                "akita:theme:oriel",
            ),
            (
                "action:theme:akita-oled",
                "Switch Theme: Akita OLED",
                "Apply the Akita OLED dark theme",
                "akita:theme:akita-oled",
            ),
            (
                "action:theme:nothing",
                "Switch Theme: Nothing",
                "Apply the Nothing monochrome theme",
                "akita:theme:nothing",
            ),
            (
                "action:audio:soundswitch",
                "SoundSwitch: Cycle Output",
                "Cycle default Windows audio output device",
                "akita:audio:cycle-output",
            ),
            (
                "action:ai:toggle-local",
                "Toggle Local AI",
                "Start or stop the local llama-server runtime",
                "akita:ai:toggle-local",
            ),
        ];

        for (id, title, subtitle, exec_target) in builtins {
            self.upsert_entry(SearchEntry {
                id: id.to_string(),
                title: title.to_string(),
                subtitle: subtitle.to_string(),
                category: "Action".to_string(),
                exec_target: exec_target.to_string(),
                launch_count: 0,
                last_used_unix: 0,
            });
        }
    }

    /// Scans Windows Start Menu `Programs` directories for `.lnk`, `.url`, and `.exe` entries.
    pub fn scan_start_menu(&mut self) -> usize {
        let mut added = 0;
        for env_key in ["APPDATA", "PROGRAMDATA"] {
            if let Some(base) = std::env::var_os(env_key) {
                let dir = PathBuf::from(base)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs");
                added += self.scan_start_menu_dir(&dir);
            }
        }
        added
    }

    /// Recursively scans a Start Menu directory for `.lnk`, `.url`, and `.exe` files.
    pub fn scan_start_menu_dir(&mut self, dir: &Path) -> usize {
        if !dir.is_dir() {
            return 0;
        }
        let mut added = 0;
        let mut stack = vec![dir.to_path_buf()];

        while let Some(current) = stack.pop() {
            let Ok(read_dir) = fs::read_dir(&current) else {
                continue;
            };
            for item in read_dir.flatten() {
                let path = item.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if !matches!(ext.to_ascii_lowercase().as_str(), "lnk" | "url" | "exe") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower_stem = stem.to_ascii_lowercase();
                if lower_stem.contains("uninstall") || lower_stem.contains("desinstalar") {
                    continue;
                }

                let full_str = path.to_string_lossy().into_owned();
                let id = format!("app:{}", full_str.to_ascii_lowercase());
                let is_new = !self.entries.iter().any(|e| e.id == id);
                self.upsert_entry(SearchEntry {
                    id,
                    title: stem.to_string(),
                    subtitle: full_str.clone(),
                    category: "Application".to_string(),
                    exec_target: full_str,
                    launch_count: 0,
                    last_used_unix: 0,
                });
                if is_new {
                    added += 1;
                }
            }
        }

        added
    }

    /// Scans common Windows Steam installation paths for installed Steam games.
    pub fn scan_steam_games(&mut self) -> usize {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for env_key in ["PROGRAMFILES(X86)", "PROGRAMFILES"] {
            if let Some(base) = std::env::var_os(env_key) {
                candidates.push(PathBuf::from(base).join("Steam"));
            }
        }
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
        candidates.push(PathBuf::from(r"C:\Program Files\Steam"));

        let mut seen = HashSet::new();
        let mut added = 0;
        for root in candidates {
            let key = root.to_string_lossy().to_ascii_lowercase();
            if seen.insert(key) && root.is_dir() {
                added += self.scan_steam_root(&root);
            }
        }
        added
    }

    /// Scans a Steam root directory (`libraryfolders.vdf` + `steamapps/appmanifest_*.acf`).
    pub fn scan_steam_root(&mut self, steam_root: &Path) -> usize {
        let mut library_roots = vec![steam_root.to_path_buf()];
        let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf_path) {
            for lib_path in parse_vdf_library_paths(&content) {
                if !library_roots.iter().any(|p| p == &lib_path) {
                    library_roots.push(lib_path);
                }
            }
        }

        let mut added = 0;
        for lib_root in library_roots {
            let steamapps = lib_root.join("steamapps");
            let Ok(read_dir) = fs::read_dir(&steamapps) else {
                continue;
            };
            for item in read_dir.flatten() {
                let path = item.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !(name.starts_with("appmanifest_")
                    && Path::new(name)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("acf")))
                {
                    continue;
                }
                let Ok(acf) = fs::read_to_string(&path) else {
                    continue;
                };
                if let Some((appid, game_name)) = parse_appmanifest(&acf) {
                    let id = format!("steam:{appid}");
                    let is_new = !self.entries.iter().any(|e| e.id == id);
                    self.upsert_entry(SearchEntry {
                        id,
                        title: game_name,
                        subtitle: format!("Steam Game (AppID {appid})"),
                        category: "Game".to_string(),
                        exec_target: format!("steam://rungameid/{appid}"),
                        launch_count: 0,
                        last_used_unix: 0,
                    });
                    if is_new {
                        added += 1;
                    }
                }
            }
        }
        added
    }

    /// Queries the index and calculator, returning up to `limit` ranked results.
    #[must_use]
    pub fn query(&self, input: &str, limit: usize) -> Vec<SearchResultItem> {
        self.query_at(input, limit, current_unix_timestamp())
    }

    /// Deterministic variant of `query` using an explicit `now_unix` timestamp.
    #[must_use]
    pub fn query_at(&self, input: &str, limit: usize, now_unix: u64) -> Vec<SearchResultItem> {
        if limit == 0 {
            return Vec::new();
        }

        let mut results = Vec::new();
        if let Some((expr, formatted)) = try_eval_query(input) {
            results.push(SearchResultItem {
                id: format!("calc:{formatted}"),
                title: formatted,
                subtitle: format!("= {expr}"),
                category: "Calculator".to_string(),
            });
            if input.trim_start().starts_with('=') || results.len() >= limit {
                results.truncate(limit);
                return results;
            }
        }

        let mut scored: Vec<(i64, &SearchEntry)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let base = fuzzy_score(input, &entry.title)?;
                let boost = frecency_weight(entry.launch_count, entry.last_used_unix, now_unix);
                Some((base + boost, entry))
            })
            .collect();

        scored.sort_by(|(score_a, a), (score_b, b)| {
            score_b
                .cmp(score_a)
                .then_with(|| b.launch_count.cmp(&a.launch_count))
                .then_with(|| a.title.cmp(&b.title))
                .then_with(|| a.id.cmp(&b.id))
        });

        let remaining = limit.saturating_sub(results.len());
        for (_, entry) in scored.into_iter().take(remaining) {
            results.push(SearchResultItem {
                id: entry.id.clone(),
                title: entry.title.clone(),
                subtitle: entry.subtitle.clone(),
                category: entry.category.clone(),
            });
        }

        results
    }

    /// Records a launch for `id` using the current wall-clock timestamp.
    pub fn record_launch(&mut self, id: &str) {
        self.record_launch_at(id, current_unix_timestamp());
    }

    /// Records a launch for `id` at an explicit Unix timestamp.
    pub fn record_launch_at(&mut self, id: &str, now_unix: u64) {
        let rec = self
            .frecency
            .entry(id.to_string())
            .or_insert(FrecencyRecord {
                launch_count: 0,
                last_used_unix: 0,
            });
        rec.launch_count = rec.launch_count.saturating_add(1);
        rec.last_used_unix = rec.last_used_unix.max(now_unix);

        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.launch_count = rec.launch_count;
            entry.last_used_unix = rec.last_used_unix;
        }
    }

    /// Saves the frecency map to a JSON file, creating parent directories if needed.
    pub fn save_frecency(&self, path: &Path) -> Result<(), SearchError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.frecency)?;
        fs::write(path, json)?;
        Ok(())
    }

    /// Loads the frecency map from a JSON file if it exists, applying counts to indexed entries.
    pub fn load_frecency(&mut self, path: &Path) -> Result<(), SearchError> {
        if !path.exists() {
            debug!(?path, "frecency store does not exist yet");
            return Ok(());
        }
        let content = fs::read_to_string(path)?;
        let loaded: HashMap<String, FrecencyRecord> = serde_json::from_str(&content)?;
        self.frecency = loaded;
        for entry in &mut self.entries {
            if let Some(rec) = self.frecency.get(&entry.id) {
                entry.launch_count = rec.launch_count;
                entry.last_used_unix = rec.last_used_unix;
            }
        }
        Ok(())
    }
}

fn current_unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Parses `"path" "..."` entries from a Steam `libraryfolders.vdf` file.
#[must_use]
pub fn parse_vdf_library_paths(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in content.lines() {
        let Some((key, val)) = parse_vdf_kv(line) else {
            continue;
        };
        if key.eq_ignore_ascii_case("path") && !val.is_empty() {
            let unescaped = val.replace("\\\\", "\\");
            paths.push(PathBuf::from(unescaped));
        }
    }
    paths
}

/// Parses `(appid, name)` from a Steam `appmanifest_*.acf` file.
#[must_use]
pub fn parse_appmanifest(content: &str) -> Option<(String, String)> {
    let mut appid = None;
    let mut name = None;
    for line in content.lines() {
        let Some((key, val)) = parse_vdf_kv(line) else {
            continue;
        };
        if key.eq_ignore_ascii_case("appid") {
            appid = Some(val);
        } else if key.eq_ignore_ascii_case("name") {
            name = Some(val);
        }
        if appid.is_some() && name.is_some() {
            break;
        }
    }
    match (appid, name) {
        (Some(id), Some(n)) if !id.is_empty() && !n.is_empty() => Some((id, n)),
        _ => None,
    }
}

fn parse_vdf_kv(line: &str) -> Option<(String, String)> {
    let mut parts = Vec::with_capacity(2);
    let mut in_quotes = false;
    let mut current = String::new();
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes {
                parts.push(core::mem::take(&mut current));
                in_quotes = false;
                if parts.len() == 2 {
                    break;
                }
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            if ch == '\\' && chars.peek() == Some(&'"') {
                chars.next();
                current.push('"');
            } else {
                current.push(ch);
            }
        }
    }

    if parts.len() == 2 {
        let val = parts.pop()?;
        let key = parts.pop()?;
        Some((key, val))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("akita_search_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn query_calculator_and_builtins() {
        let index = SearchIndex::new();
        let calc_res = index.query("=18% of 240", 5);
        assert_eq!(calc_res.len(), 1);
        assert_eq!(calc_res[0].category, "Calculator");
        assert_eq!(calc_res[0].title, "43.2");

        let theme_res = index.query("oled", 5);
        assert_eq!(theme_res[0].title, "Switch Theme: Akita OLED");
    }

    #[test]
    fn frecency_ordering_and_persistence() {
        let dir = temp_dir("frecency");
        let store_path = dir.join("frecency.json");

        let mut index = SearchIndex::new();
        index.upsert_entry(SearchEntry {
            id: "app:vscode".to_string(),
            title: "Visual Studio Code".to_string(),
            subtitle: "Code".to_string(),
            category: "Application".to_string(),
            exec_target: "code.exe".to_string(),
            launch_count: 0,
            last_used_unix: 0,
        });
        index.upsert_entry(SearchEntry {
            id: "app:vs".to_string(),
            title: "Visual Studio".to_string(),
            subtitle: "IDE".to_string(),
            category: "Application".to_string(),
            exec_target: "devenv.exe".to_string(),
            launch_count: 0,
            last_used_unix: 0,
        });

        let now = 1_700_000_000;
        // Boost Visual Studio Code with repeated recent launches.
        for _ in 0..5 {
            index.record_launch_at("app:vscode", now - 60);
        }
        index.save_frecency(&store_path).unwrap();

        let mut reloaded = SearchIndex::new();
        reloaded.upsert_entry(SearchEntry {
            id: "app:vscode".to_string(),
            title: "Visual Studio Code".to_string(),
            subtitle: "Code".to_string(),
            category: "Application".to_string(),
            exec_target: "code.exe".to_string(),
            launch_count: 0,
            last_used_unix: 0,
        });
        reloaded.upsert_entry(SearchEntry {
            id: "app:vs".to_string(),
            title: "Visual Studio".to_string(),
            subtitle: "IDE".to_string(),
            category: "Application".to_string(),
            exec_target: "devenv.exe".to_string(),
            launch_count: 0,
            last_used_unix: 0,
        });
        reloaded.load_frecency(&store_path).unwrap();

        let results = reloaded.query_at("vs", 5, now);
        assert_eq!(results[0].id, "app:vscode");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_start_menu_and_steam_vdf() {
        let dir = temp_dir("scan");
        let start_menu = dir.join("StartMenu");
        fs::create_dir_all(start_menu.join("Sub")).unwrap();
        fs::write(start_menu.join("Notepad.lnk"), b"").unwrap();
        fs::write(start_menu.join("Sub").join("Uninstall App.lnk"), b"").unwrap();

        let steam_root = dir.join("Steam");
        let steamapps = steam_root.join("steamapps");
        fs::create_dir_all(&steamapps).unwrap();
        let lib2 = dir.join("SteamLib2");
        fs::create_dir_all(lib2.join("steamapps")).unwrap();

        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            steam_root.to_string_lossy().replace('\\', "\\\\"),
            lib2.to_string_lossy().replace('\\', "\\\\")
        );
        fs::write(steamapps.join("libraryfolders.vdf"), vdf).unwrap();
        fs::write(
            lib2.join("steamapps").join("appmanifest_730.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"name\"\t\t\"Counter-Strike 2\"\n}\n",
        )
        .unwrap();

        let mut index = SearchIndex::new();
        assert_eq!(index.scan_start_menu_dir(&start_menu), 1);
        assert_eq!(index.scan_steam_root(&steam_root), 1);

        let cs = index.query("cs2", 5);
        assert!(cs.iter().any(|r| r.id == "steam:730"));
        let np = index.query("notepad", 5);
        assert!(np.iter().any(|r| r.title == "Notepad"));

        let _ = fs::remove_dir_all(&dir);
    }
}
