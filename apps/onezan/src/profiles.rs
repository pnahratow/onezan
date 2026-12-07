//! Profiles: people sharing onezan on one computer, each with their own practice history, their
//! own instrument and its sound, and their own settings for practising (see
//! `settings::Settings::personal`). What belongs to the computer (audio, MIDI keyboard and
//! timing, timing calibration, the window) is shared.
//!
//! The list is `<config dir>/profiles.json`. The first profile, `main`, keeps the files where
//! onezan kept them before there were profiles (`settings.json`, `progress.sqlite`), so nothing
//! moves and an older onezan still finds them. Every other profile has a folder of its own:
//! `<config dir>/profiles/<id>/settings.json`, and `progress.sqlite` and `instruments/` (the
//! saved sounds) in `<data dir>/profiles/<id>/`.
//! Without the list there is one profile, `main`, named after the person logged in.
//!
//! A deleted profile's folders are moved aside (`profiles/<id>.deleted-<time>`), not removed.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The id of the first profile, whose files are where they were before profiles.
pub const MAIN: &str = "main";

/// The longest name kept, in characters.
pub const MAX_NAME: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Its folder's name (`main`: no folder).
    pub id: String,
    pub name: String,
}

/// The profiles and the one in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profiles {
    /// The id of the one in use.
    pub current: String,
    pub list: Vec<Profile>,
}

impl Profiles {
    /// One profile, `main`, named after the person logged in.
    fn first() -> Self {
        Self {
            current: MAIN.to_owned(),
            list: vec![Profile {
                id: MAIN.to_owned(),
                name: login_name().unwrap_or_else(|| crate::i18n::tr!("profiles-player", n = 1)),
            }],
        }
    }

    /// The list from the usual place (see the module), never failing: problems are logged and
    /// the list is the one profile.
    pub fn open() -> Self {
        crate::settings::config_dir().map_or_else(Self::first, |dir| Self::load(&dir))
    }

    /// The list kept in `config` (a missing or unreadable one: the first profile alone).
    pub fn load(config: &Path) -> Self {
        let path = config.join("profiles.json");
        let read = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .map_err(|e| log::warn!("cannot read {}: {e}; one profile", path.display()))
                .ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => {
                log::warn!("cannot read {}: {e}; one profile", path.display());
                None
            }
        };
        read.map_or_else(Self::first, Self::repaired)
    }

    /// Fit to use: `main` is always there (first), ids are folder names and appear once, the
    /// current one is in the list.
    fn repaired(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.list
            .retain(|p| (p.id == MAIN || valid_id(&p.id)) && seen.insert(p.id.clone()));
        if !self.list.iter().any(|p| p.id == MAIN) {
            self.list.insert(0, Self::first().list.remove(0));
        }
        for p in &mut self.list {
            p.name = clean_name(&p.name).unwrap_or_else(|| p.id.clone());
        }
        if !self.list.iter().any(|p| p.id == self.current) {
            MAIN.clone_into(&mut self.current);
        }
        self
    }

    /// Writes the list to the usual place. Problems are logged.
    pub fn save(&self) {
        if let Some(dir) = crate::settings::config_dir()
            && let Err(e) = self.save_to(&dir)
        {
            log::warn!("cannot save the profiles: {e}");
        }
    }

    pub fn save_to(&self, config: &Path) -> io::Result<()> {
        fs::create_dir_all(config)?;
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        let path = config.join("profiles.json");
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)
    }

    /// The name of the one in use.
    pub fn current_name(&self) -> &str {
        self.get(&self.current).map_or("", |p| p.name.as_str())
    }

    pub fn get(&self, id: &str) -> Option<&Profile> {
        self.list.iter().find(|p| p.id == id)
    }

    /// Adds a profile called `name` (cleaned up; empty: a "Player n"), not yet in use. Its id:
    /// the smallest number from 2 up whose folders do not exist under `config` and `data`.
    pub fn add(&mut self, name: &str, config: Option<&Path>, data: Option<&Path>) -> String {
        let taken = |id: &str| {
            self.get(id).is_some()
                || [config, data]
                    .into_iter()
                    .flatten()
                    .any(|d| d.join("profiles").join(id).exists())
        };
        let id = (2..=u32::MAX)
            .map(|n| n.to_string())
            .find(|id| !taken(id))
            .unwrap_or_default();
        let name = clean_name(name)
            .unwrap_or_else(|| crate::i18n::tr!("profiles-player", n = self.list.len().saturating_add(1)));
        self.list.push(Profile { id: id.clone(), name });
        id
    }

    /// Renames the profile `id`; an empty name changes nothing.
    pub fn rename(&mut self, id: &str, name: &str) {
        if let (Some(p), Some(name)) = (self.list.iter_mut().find(|p| p.id == id), clean_name(name)) {
            p.name = name;
        }
    }

    /// Takes the profile `id` off the list and moves its folders aside. `main` cannot go (its
    /// files are onezan's own), nor the one in use. Whether it went.
    pub fn delete(&mut self, id: &str, config: Option<&Path>, data: Option<&Path>) -> bool {
        if id == MAIN || id == self.current || self.get(id).is_none() {
            return false;
        }
        self.list.retain(|p| p.id != id);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        for dir in [config, data].into_iter().flatten() {
            let from = dir.join("profiles").join(id);
            let to = dir.join("profiles").join(format!("{id}.deleted-{stamp}"));
            if let Err(e) = fs::rename(&from, &to)
                && e.kind() != io::ErrorKind::NotFound
            {
                log::warn!("cannot move {} aside: {e}", from.display());
            }
        }
        true
    }
}

/// The settings file of the profile `id`, under the config folder.
pub fn settings_path(config: &Path, id: &str) -> PathBuf {
    folder(config, id).join("settings.json")
}

/// The practice history of the profile `id`, under the data folder.
pub fn progress_path(data: &Path, id: &str) -> PathBuf {
    folder(data, id).join("progress.sqlite")
}

/// The saved sounds of the profile `id` (one file per plugin), under the data folder.
pub fn instruments_dir(data: &Path, id: &str) -> PathBuf {
    folder(data, id).join("instruments")
}

fn folder(base: &Path, id: &str) -> PathBuf {
    if id == MAIN {
        base.to_owned()
    } else {
        base.join("profiles").join(id)
    }
}

/// An id that is safe as a folder name: digits only (as [`Profiles::add`] makes them).
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 9 && id.bytes().all(|b| b.is_ascii_digit())
}

/// `name` on one line, trimmed and at most [`MAX_NAME`] characters; `None` when empty.
pub fn clean_name(name: &str) -> Option<String> {
    let one_line: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let trimmed: String = one_line.trim().chars().take(MAX_NAME).collect();
    let trimmed = trimmed.trim_end().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// The name of the person logged in, capitalised ("philipp": "Philipp").
fn login_name() -> Option<String> {
    let var = if cfg!(windows) { "USERNAME" } else { "USER" };
    let name = clean_name(&std::env::var(var).ok()?)?;
    let mut chars = name.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("onezan-profiles-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn without_a_list_there_is_one_profile_in_the_old_places() {
        let dir = temp("none");
        let p = Profiles::load(&dir);
        assert_eq!(p.list.len(), 1);
        assert_eq!(p.current, MAIN);
        assert_ne!(p.current_name(), "");
        assert_eq!(settings_path(&dir, MAIN), dir.join("settings.json"));
        assert_eq!(progress_path(&dir, MAIN), dir.join("progress.sqlite"));
    }

    #[test]
    fn profiles_are_added_saved_and_read_back() {
        let dir = temp("roundtrip");
        let mut p = Profiles::load(&dir);
        let id = p.add("  Anna\n ", Some(&dir), None);
        assert_eq!(id, "2");
        p.current.clone_from(&id);
        p.save_to(&dir).unwrap();
        let again = Profiles::load(&dir);
        assert_eq!(again, p);
        assert_eq!(again.current_name(), "Anna");
        assert_eq!(settings_path(&dir, &id), dir.join("profiles/2/settings.json"));
    }

    #[test]
    fn a_new_id_skips_folders_left_behind() {
        let dir = temp("taken");
        fs::create_dir_all(dir.join("profiles/2")).unwrap();
        let mut p = Profiles::load(&dir);
        assert_eq!(p.add("", Some(&dir), Some(&dir)), "3");
        assert_eq!(p.list[1].name, "Player 2");
    }

    #[test]
    fn deleting_moves_the_folders_aside_and_keeps_main_and_the_one_in_use() {
        let dir = temp("delete");
        let mut p = Profiles::load(&dir);
        let anna = p.add("Anna", Some(&dir), None);
        fs::create_dir_all(dir.join("profiles").join(&anna)).unwrap();
        fs::write(settings_path(&dir, &anna), "{}").unwrap();
        assert!(!p.delete(MAIN, Some(&dir), None));
        p.current.clone_from(&anna);
        assert!(!p.delete(&anna, Some(&dir), None));
        MAIN.clone_into(&mut p.current);
        assert!(p.delete(&anna, Some(&dir), None));
        assert!(p.get(&anna).is_none());
        assert!(!dir.join("profiles").join(&anna).exists());
        let aside = fs::read_dir(dir.join("profiles")).unwrap().count();
        assert_eq!(aside, 1, "moved aside, not removed");
    }

    #[test]
    fn a_damaged_list_is_repaired() {
        let dir = temp("repair");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("profiles.json"),
            r#"{ "current": "9", "list": [
                { "id": "../x", "name": "Evil" },
                { "id": "2", "name": "Anna" },
                { "id": "2", "name": "Twice" },
                { "id": "3", "name": "   " } ] }"#,
        )
        .unwrap();
        let p = Profiles::load(&dir);
        let ids: Vec<_> = p.list.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, [MAIN, "2", "3"]);
        assert_eq!(p.current, MAIN);
        assert_eq!(p.list[2].name, "3");
    }

    #[test]
    fn names_are_one_trimmed_line() {
        assert_eq!(clean_name(" a\tb\n"), Some("a b".to_owned()));
        assert_eq!(clean_name("\n "), None);
        assert_eq!(clean_name(&"x".repeat(100)).unwrap().len(), MAX_NAME);
    }
}
