//! The state folder, `$XDG_STATE_HOME/curlicue`: the session log and the
//! settings (seats, keys, options). Tests never get one, so they never
//! touch a real save.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn state_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".local/state")))
        .or_else(|| std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from))?;
    let dir = base.join("curlicue");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// `key = value` lines.
#[derive(Default, Clone, Debug)]
pub struct Kv(pub BTreeMap<String, String>);

impl Kv {
    pub fn parse(text: &str) -> Kv {
        let mut m = BTreeMap::new();
        for l in text.lines() {
            let l = l.trim();
            if l.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = l.split_once('=') {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Kv(m)
    }
    pub fn text(&self, head: &str) -> String {
        let mut s = format!("# {head}\n");
        for (k, v) in &self.0 {
            s.push_str(&format!("{k} = {v}\n"));
        }
        s
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(|s| s.as_str())
    }
    pub fn set(&mut self, k: &str, v: impl ToString) {
        self.0.insert(k.to_string(), v.to_string());
    }
    pub fn load(file: &str) -> Kv {
        state_dir().and_then(|d| std::fs::read_to_string(d.join(file)).ok()).map(|t| Kv::parse(&t)).unwrap_or_default()
    }
    pub fn save(&self, file: &str, head: &str) {
        let Some(d) = state_dir() else { return };
        if let Err(e) = std::fs::write(d.join(file), self.text(head)) {
            log::warn!("could not save {file}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_state_folder_in_tests() {
        assert!(state_dir().is_none());
        let kv = Kv::parse("# x\na = 1\n b=two words \n");
        assert_eq!(kv.get("b"), Some("two words"));
        assert_eq!(kv.get("a"), Some("1"));
    }
}
