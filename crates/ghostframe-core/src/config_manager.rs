use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct ConfigManager {
    config_path: PathBuf,
    auto_exclude: Mutex<HashSet<String>>,
}

impl ConfigManager {
    pub fn new() -> Self {
        let config_path = if let Ok(appdata) = env::var("APPDATA") {
            let dir = PathBuf::from(&appdata).join("GhostFrame");
            let _ = fs::create_dir_all(&dir);
            let new_path = dir.join("rules.txt");

            // Preserve legacy rules if present
            let legacy_path = PathBuf::from(&appdata)
                .join("obs-studio")
                .join("plugin_config")
                .join("obs-hidder-win")
                .join("rules.txt");
            if !new_path.exists() && legacy_path.exists() {
                let _ = fs::copy(&legacy_path, &new_path);
            }
            new_path
        } else {
            PathBuf::from("ghostframe-rules.txt")
        };

        let mgr = Self {
            config_path,
            auto_exclude: Mutex::new(HashSet::new()),
        };
        mgr.load();
        mgr
    }

    pub fn load(&self) -> bool {
        let Ok(content) = fs::read_to_string(&self.config_path) else {
            return false;
        };
        let mut set = self.auto_exclude.lock().unwrap();
        set.clear();
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                set.insert(trimmed.to_lowercase());
            }
        }
        true
    }

    pub fn save(&self) -> bool {
        let set = self.auto_exclude.lock().unwrap();
        let mut out = String::from(
            "# GhostFrame Auto-Exclude Rules\n# Add process names (e.g. discord.exe, telegram.exe, whatsapp.exe)\n",
        );
        let mut items: Vec<&String> = set.iter().collect();
        items.sort();
        for proc_name in items {
            out.push_str(proc_name);
            out.push('\n');
        }
        fs::write(&self.config_path, out).is_ok()
    }

    pub fn add_auto_exclude(&self, process_name: &str) {
        let trimmed = process_name.trim();
        if trimmed.is_empty() {
            return;
        }
        {
            let mut set = self.auto_exclude.lock().unwrap();
            set.insert(trimmed.to_lowercase());
        }
        self.save();
    }

    pub fn remove_auto_exclude(&self, process_name: &str) {
        let trimmed = process_name.trim();
        if trimmed.is_empty() {
            return;
        }
        {
            let mut set = self.auto_exclude.lock().unwrap();
            set.remove(&trimmed.to_lowercase());
        }
        self.save();
    }

    pub fn should_auto_exclude(&self, process_name: &str) -> bool {
        if process_name.trim().is_empty() {
            return false;
        }
        let set = self.auto_exclude.lock().unwrap();
        set.contains(&process_name.trim().to_lowercase())
    }

    pub fn get_auto_exclude_list(&self) -> Vec<String> {
        let set = self.auto_exclude.lock().unwrap();
        let mut items: Vec<String> = set.iter().cloned().collect();
        items.sort();
        items
    }
}

impl Default for ConfigManager {
    fn default() -> Self {
        Self::new()
    }
}
