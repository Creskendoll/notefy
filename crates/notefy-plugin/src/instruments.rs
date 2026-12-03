//! Disk persistence and DAW project state for the active tab instrument.

use notefy_dsp::tab::{
    ActiveInstrumentSnapshot, InstrumentAction, InstrumentEntry, InstrumentError,
    InstrumentLibrary, InstrumentProfile,
};
use std::path::PathBuf;

pub fn default_config_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(|dir| PathBuf::from(dir).join("Notefy").join("instruments.json"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(dir).join("notefy").join("instruments.json"));
        }
        std::env::var_os("HOME").map(|dir| {
            PathBuf::from(dir)
                .join(".config")
                .join("notefy")
                .join("instruments.json")
        })
    }
}

pub struct InstrumentStore {
    library: InstrumentLibrary,
    working_profile: InstrumentProfile,
    config_path: Option<PathBuf>,
    revision: u64,
}

impl InstrumentStore {
    pub fn load(config_path: Option<PathBuf>, persisted_snapshot_json: &str) -> Self {
        let library = config_path
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|json| InstrumentLibrary::from_json_lossy(&json))
            .unwrap_or_default();

        let snapshot = if persisted_snapshot_json.is_empty() {
            None
        } else {
            ActiveInstrumentSnapshot::from_json(persisted_snapshot_json)
        };

        let working_profile = snapshot
            .as_ref()
            .map(|snap| snap.to_profile())
            .unwrap_or_else(|| library.active_entry().profile);

        let mut store = Self {
            library,
            working_profile,
            config_path,
            revision: 1,
        };
        // Honor snapshot selection when the ID exists in the library; an unknown ID
        // (deleted globally, other machine) keeps the library fallback ID while the
        // snapshot tuning still restores the exact project tuning.
        if let Some(snapshot) = snapshot {
            if store.library.find(&snapshot.id).is_some() {
                store.library.select(&snapshot.id).ok();
                store.working_profile = snapshot.to_profile();
            }
        }
        store
    }

    pub fn save_to_disk(&self) -> std::io::Result<()> {
        let Some(path) = &self.config_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp = path.with_file_name(format!(
            "instruments.{}.{}.tmp",
            std::process::id(),
            self.revision
        ));
        std::fs::write(&tmp, self.library.to_json())?;
        std::fs::rename(&tmp, path)
    }

    /// Import custom instruments another instance saved after this store loaded.
    fn merge_disk_custom_entries(&mut self, deleted_id: Option<&str>) {
        let Some(path) = &self.config_path else {
            return;
        };
        let Ok(json) = std::fs::read_to_string(path) else {
            return;
        };
        let disk = InstrumentLibrary::from_json_lossy(&json);
        let active_id = self.library.active_id().to_owned();
        for entry in disk.custom_entries() {
            if deleted_id == Some(entry.id.as_str()) || self.library.find(&entry.id).is_some() {
                continue;
            }
            // shortcut: imported entries get a fresh local id; tunings merge, ids stay instance-local.
            let _ = self.library.save_new(
                &entry.profile.name,
                entry.profile.strings.clone(),
                entry.profile.max_fret,
            );
        }
        // save_new selects the imported entry; keep the caller's selection.
        self.library.select(&active_id).ok();
    }

    pub fn apply_action(
        &mut self,
        action: InstrumentAction,
        persisted_field: &parking_lot::RwLock<String>,
    ) -> Result<(), InstrumentError> {
        let mut library_mutated = false;
        match action {
            InstrumentAction::Select { id } => {
                let entry = self.library.select(&id)?;
                self.working_profile = entry.profile;
            }
            InstrumentAction::SaveAsNew {
                name,
                strings,
                max_fret,
            } => {
                self.merge_disk_custom_entries(None);
                let entry = self.library.save_new(&name, strings, max_fret)?;
                self.working_profile = entry.profile;
                library_mutated = true;
            }
            InstrumentAction::UpdateCustom {
                id,
                strings,
                max_fret,
            } => {
                self.merge_disk_custom_entries(None);
                let entry = self.library.update_custom(&id, strings, max_fret)?;
                self.working_profile = entry.profile;
                library_mutated = true;
            }
            InstrumentAction::RenameCustom { id, new_name } => {
                self.merge_disk_custom_entries(None);
                let was_active = self.library.active_id() == id;
                let entry = self.library.rename_custom(&id, &new_name)?;
                if was_active {
                    self.working_profile.name = entry.profile.name.clone();
                }
                library_mutated = true;
            }
            InstrumentAction::DeleteCustom { id } => {
                self.merge_disk_custom_entries(Some(&id));
                let was_active = self.library.active_id() == id;
                self.library.delete_custom(&id)?;
                if was_active {
                    self.working_profile = self.library.active_entry().profile;
                }
                library_mutated = true;
            }
            InstrumentAction::EditWorking { strings, max_fret } => {
                self.working_profile = InstrumentProfile::from_strings(
                    self.working_profile.name.clone(),
                    strings,
                    max_fret,
                );
            }
        }
        if library_mutated {
            if let Err(err) = self.save_to_disk() {
                nih_plug::nih_log!("Notefy: failed to save instruments: {err}");
            }
        }
        *persisted_field.write() = self.active_snapshot().to_json();
        self.revision += 1;
        Ok(())
    }

    pub fn entries(&self) -> Vec<InstrumentEntry> {
        self.library.all_entries()
    }

    pub fn active_id(&self) -> &str {
        self.library.active_id()
    }

    pub fn working_profile(&self) -> &InstrumentProfile {
        &self.working_profile
    }

    pub fn active_snapshot(&self) -> ActiveInstrumentSnapshot {
        ActiveInstrumentSnapshot {
            id: self.library.active_id().to_owned(),
            name: self.working_profile.name.clone(),
            strings: self.working_profile.strings.clone(),
            max_fret: self.working_profile.max_fret,
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_config_path(tag: &str) -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir()
            .join(format!(
                "notefy-instruments-{}-{}-{}",
                std::process::id(),
                n,
                tag
            ))
            .join("instruments.json")
    }

    #[test]
    fn store_persists_custom_instruments_across_reload() {
        let path = temp_config_path("persist");
        let persisted = parking_lot::RwLock::new(String::new());
        let mut store = InstrumentStore::load(Some(path.clone()), "");
        store
            .apply_action(
                InstrumentAction::SaveAsNew {
                    name: "Drop D".to_owned(),
                    strings: vec![64, 59, 55, 50, 45, 38],
                    max_fret: 24,
                },
                &persisted,
            )
            .unwrap();

        let snapshot = persisted.read().clone();
        assert!(!snapshot.is_empty());
        let rev = store.revision();
        assert!(rev > 1);

        let reloaded = InstrumentStore::load(Some(path.clone()), &snapshot);
        assert_eq!(reloaded.active_id(), store.active_id());
        assert_eq!(
            reloaded.working_profile().strings,
            vec![64, 59, 55, 50, 45, 38]
        );
        assert!(reloaded
            .entries()
            .iter()
            .any(|e| e.profile.name == "Drop D"));

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn store_restores_daw_snapshot_when_custom_id_missing() {
        let path = temp_config_path("missing-id");
        let persisted = parking_lot::RwLock::new(String::new());
        let mut store = InstrumentStore::load(Some(path.clone()), "");
        store
            .apply_action(
                InstrumentAction::SaveAsNew {
                    name: "Temp".to_owned(),
                    strings: vec![64, 59, 55, 50, 45, 38],
                    max_fret: 24,
                },
                &persisted,
            )
            .unwrap();
        let snapshot = persisted.read().clone();

        // Delete the custom file (custom instrument gone globally).
        std::fs::remove_dir_all(path.parent().unwrap()).ok();

        let restored = InstrumentStore::load(Some(path.clone()), &snapshot);
        assert_eq!(restored.active_id(), "builtin:guitar-6");
        // Exact project tuning is restored from the snapshot despite the missing ID.
        assert_eq!(
            restored.working_profile().strings,
            vec![64, 59, 55, 50, 45, 38]
        );
        assert_eq!(restored.working_profile().name, "Temp");

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn store_handles_missing_and_corrupt_files() {
        let builtin_count = notefy_dsp::tab::InstrumentLibrary::builtin_entries().len();
        let missing = temp_config_path("missing");
        let store = InstrumentStore::load(Some(missing.clone()), "");
        assert_eq!(store.entries().len(), builtin_count);
        assert_eq!(store.active_id(), "builtin:guitar-6");

        let corrupt = temp_config_path("corrupt");
        std::fs::create_dir_all(corrupt.parent().unwrap()).unwrap();
        std::fs::write(&corrupt, "{{not json").unwrap();
        let store = InstrumentStore::load(Some(corrupt.clone()), "");
        assert_eq!(store.entries().len(), builtin_count);
        assert_eq!(store.active_id(), "builtin:guitar-6");

        std::fs::remove_dir_all(missing.parent().unwrap()).ok();
        std::fs::remove_dir_all(corrupt.parent().unwrap()).ok();
    }

    fn tmp_files(config_path: &std::path::Path) -> Vec<String> {
        let Some(dir) = config_path.parent() else {
            return Vec::new();
        };
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.ends_with(".tmp"))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn entry_names(store: &InstrumentStore) -> Vec<String> {
        store
            .entries()
            .iter()
            .map(|entry| entry.profile.name.clone())
            .collect()
    }

    #[test]
    fn two_instances_do_not_clobber_custom_instruments() {
        let path = temp_config_path("two-instances");
        let persisted_a = parking_lot::RwLock::new(String::new());
        let persisted_b = parking_lot::RwLock::new(String::new());
        let mut a = InstrumentStore::load(Some(path.clone()), "");
        let mut b = InstrumentStore::load(Some(path.clone()), "");

        a.apply_action(
            InstrumentAction::SaveAsNew {
                name: "Drop D".to_owned(),
                strings: vec![64, 59, 55, 50, 45, 38],
                max_fret: 24,
            },
            &persisted_a,
        )
        .unwrap();
        b.apply_action(
            InstrumentAction::Select {
                id: "builtin:bass-4".to_owned(),
            },
            &persisted_b,
        )
        .unwrap();
        b.apply_action(
            InstrumentAction::SaveAsNew {
                name: "Open G".to_owned(),
                strings: vec![62, 59, 55, 50, 45, 43],
                max_fret: 24,
            },
            &persisted_b,
        )
        .unwrap();

        let names = entry_names(&InstrumentStore::load(Some(path.clone()), ""));
        assert!(names.iter().any(|name| name == "Drop D"));
        assert!(names.iter().any(|name| name == "Open G"));
        assert!(tmp_files(&path).is_empty());

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn select_and_edit_working_do_not_overwrite_disk() {
        let path = temp_config_path("no-write-select");
        let persisted_a = parking_lot::RwLock::new(String::new());
        let persisted_b = parking_lot::RwLock::new(String::new());
        let mut a = InstrumentStore::load(Some(path.clone()), "");
        a.apply_action(
            InstrumentAction::SaveAsNew {
                name: "Drop D".to_owned(),
                strings: vec![64, 59, 55, 50, 45, 38],
                max_fret: 24,
            },
            &persisted_a,
        )
        .unwrap();

        // B saves after A loaded, so only a merge can keep this entry on disk.
        let mut b = InstrumentStore::load(Some(path.clone()), "");
        b.apply_action(
            InstrumentAction::SaveAsNew {
                name: "Open G".to_owned(),
                strings: vec![62, 59, 55, 50, 45, 43],
                max_fret: 24,
            },
            &persisted_b,
        )
        .unwrap();

        a.apply_action(
            InstrumentAction::Select {
                id: "builtin:bass-4".to_owned(),
            },
            &persisted_a,
        )
        .unwrap();
        a.apply_action(
            InstrumentAction::EditWorking {
                strings: vec![64, 59, 55, 50, 45, 36],
                max_fret: 22,
            },
            &persisted_a,
        )
        .unwrap();
        assert_eq!(a.working_profile().strings, vec![64, 59, 55, 50, 45, 36]);

        let names = entry_names(&InstrumentStore::load(Some(path.clone()), ""));
        assert!(names.iter().any(|name| name == "Drop D"));
        assert!(names.iter().any(|name| name == "Open G"));
        assert!(tmp_files(&path).is_empty());

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn update_rename_delete_custom_roundtrip() {
        let path = temp_config_path("crud-roundtrip");
        let persisted = parking_lot::RwLock::new(String::new());
        let mut store = InstrumentStore::load(Some(path.clone()), "");
        store
            .apply_action(
                InstrumentAction::SaveAsNew {
                    name: "Drop C".to_owned(),
                    strings: vec![62, 57, 53, 48, 43, 36],
                    max_fret: 24,
                },
                &persisted,
            )
            .unwrap();
        let id = store.active_id().to_owned();
        assert_eq!(id, "custom:1");

        store
            .apply_action(
                InstrumentAction::UpdateCustom {
                    id: id.clone(),
                    strings: vec![62, 57, 53, 48, 43, 34],
                    max_fret: 22,
                },
                &persisted,
            )
            .unwrap();
        let reloaded = InstrumentStore::load(Some(path.clone()), "");
        let entry = reloaded
            .entries()
            .into_iter()
            .find(|entry| entry.id == id)
            .unwrap();
        assert_eq!(entry.profile.strings, vec![62, 57, 53, 48, 43, 34]);
        assert_eq!(entry.profile.max_fret, 22);

        store
            .apply_action(
                InstrumentAction::RenameCustom {
                    id: id.clone(),
                    new_name: "Drop C#".to_owned(),
                },
                &persisted,
            )
            .unwrap();
        let reloaded = InstrumentStore::load(Some(path.clone()), "");
        let entry = reloaded
            .entries()
            .into_iter()
            .find(|entry| entry.id == id)
            .unwrap();
        assert_eq!(entry.profile.name, "Drop C#");

        store
            .apply_action(
                InstrumentAction::DeleteCustom { id: id.clone() },
                &persisted,
            )
            .unwrap();
        let reloaded = InstrumentStore::load(Some(path.clone()), "");
        assert!(reloaded.entries().iter().all(|entry| entry.id != id));
        assert!(tmp_files(&path).is_empty());

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
