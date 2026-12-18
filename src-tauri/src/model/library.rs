//! Fixture library: built-in profiles shipped with Beamline plus the user's
//! own profiles, shared by all projects.
//!
//! * Built-in profiles live as JSON in `src-tauri/fixtures/` and are embedded
//!   into the binary at compile time.
//! * User profiles live in `<data dir>/beamline/fixtures/*.json`. A user
//!   profile with the same id as a built-in one overrides it ("customized");
//!   removing the override restores the built-in version.
//!
//! Projects only reference profiles by id, so fixes to built-in profiles reach
//! every project automatically unless the user has customized that profile.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use super::fixture::{ChannelRole, FixtureProfile};
use super::fsutil::write_atomic;
use super::project::Project;

/// Built-in fixture profiles (see `src-tauri/fixtures/README.md` for sources).
const BUILTIN_SOURCES: &[(&str, &str)] = &[
    (
        "eurolite-led-tmh-6.json",
        include_str!("../../fixtures/eurolite-led-tmh-6.json"),
    ),
    (
        "purelight-muvy-spot-one.json",
        include_str!("../../fixtures/purelight-muvy-spot-one.json"),
    ),
    (
        "laserworld-el-230rgb-mk2.json",
        include_str!("../../fixtures/laserworld-el-230rgb-mk2.json"),
    ),
    (
        "eurolite-led-bc-6.json",
        include_str!("../../fixtures/eurolite-led-bc-6.json"),
    ),
    (
        "lightmaxx-led-nano-par-12x1w.json",
        include_str!("../../fixtures/lightmaxx-led-nano-par-12x1w.json"),
    ),
    (
        "vymaksras-led-par-oem.json",
        include_str!("../../fixtures/vymaksras-led-par-oem.json"),
    ),
];

/// All built-in fixture profiles, parsed once from the embedded JSON files.
pub fn builtin_fixtures() -> Vec<FixtureProfile> {
    static BUILTINS: OnceLock<Vec<FixtureProfile>> = OnceLock::new();
    BUILTINS
        .get_or_init(|| {
            BUILTIN_SOURCES
                .iter()
                .map(|(file, json)| {
                    serde_json::from_str(json).unwrap_or_else(|e| {
                        panic!("built-in fixture {file} is not a valid profile: {e}")
                    })
                })
                .collect()
        })
        .clone()
}

pub fn is_builtin(id: &str) -> bool {
    builtin_fixtures().iter().any(|f| f.id == id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixtureOrigin {
    /// Shipped with Beamline, unmodified.
    Builtin,
    /// Shipped with Beamline, overridden by a user copy.
    Customized,
    /// Created or imported by the user.
    User,
}

pub struct FixtureLibrary {
    /// Folder holding the user's profiles; `None` keeps everything in memory (tests).
    dir: Option<PathBuf>,
    user: BTreeMap<String, FixtureProfile>,
}

impl FixtureLibrary {
    pub fn default_dir() -> PathBuf {
        Project::data_root().join("fixtures")
    }

    /// Opens the user library in `dir`, skipping files that are not valid profiles.
    pub fn open(dir: PathBuf) -> Self {
        let mut user = BTreeMap::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect();
            paths.sort();
            for path in paths {
                match fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|raw| {
                        serde_json::from_str::<FixtureProfile>(&raw).map_err(|e| e.to_string())
                    }) {
                    Ok(profile) => {
                        user.insert(profile.id.clone(), profile);
                    }
                    Err(err) => eprintln!("Beamline: ignoring fixture {}: {err}", path.display()),
                }
            }
        }
        Self {
            dir: Some(dir),
            user,
        }
    }

    pub fn in_memory() -> Self {
        Self {
            dir: None,
            user: BTreeMap::new(),
        }
    }

    /// Effective profiles: built-ins (or their user overrides) first, then the
    /// user's own profiles sorted by manufacturer and name.
    pub fn profiles(&self) -> Vec<FixtureProfile> {
        let builtins = builtin_fixtures();
        let mut out: Vec<FixtureProfile> = builtins
            .iter()
            .map(|b| self.user.get(&b.id).cloned().unwrap_or_else(|| b.clone()))
            .collect();
        let mut own: Vec<FixtureProfile> = self
            .user
            .values()
            .filter(|p| !builtins.iter().any(|b| b.id == p.id))
            .cloned()
            .collect();
        own.sort_by(|a, b| {
            (a.manufacturer.to_lowercase(), a.name.to_lowercase())
                .cmp(&(b.manufacturer.to_lowercase(), b.name.to_lowercase()))
        });
        out.extend(own);
        out
    }

    pub fn origins(&self) -> BTreeMap<String, FixtureOrigin> {
        let mut out: BTreeMap<String, FixtureOrigin> = builtin_fixtures()
            .into_iter()
            .map(|b| (b.id, FixtureOrigin::Builtin))
            .collect();
        for id in self.user.keys() {
            let origin = if out.contains_key(id) {
                FixtureOrigin::Customized
            } else {
                FixtureOrigin::User
            };
            out.insert(id.clone(), origin);
        }
        out
    }

    /// The user's own and customized profiles (everything that is not a
    /// stock built-in), i.e. what has to travel along in a backup.
    pub fn custom_profiles(&self) -> Vec<FixtureProfile> {
        self.user.values().cloned().collect()
    }

    /// Whether the library already has a profile with this id.
    pub fn contains(&self, id: &str) -> bool {
        self.user.contains_key(id) || is_builtin(id)
    }

    /// The effective profile for `id` (user copy first, then built-in).
    pub fn get(&self, id: &str) -> Option<FixtureProfile> {
        self.user
            .get(id)
            .cloned()
            .or_else(|| builtin_fixtures().into_iter().find(|b| b.id == id))
    }

    /// Creates or updates a user profile. Saving a profile identical to its
    /// built-in counterpart removes the override instead.
    pub fn save(&mut self, profile: FixtureProfile) -> Result<(), String> {
        validate_profile(&profile)?;
        self.store(profile)
    }

    /// Takes over a profile from a backup or project bundle, replacing the
    /// library's version. Not re-validated: imported data is kept as-is
    /// rather than dropped (same as `adopt_missing`).
    pub fn import(&mut self, profile: FixtureProfile) -> Result<(), String> {
        self.store(profile)
    }

    fn store(&mut self, profile: FixtureProfile) -> Result<(), String> {
        if profile.id.trim().is_empty() {
            return Err("Profil-ID darf nicht leer sein.".to_string());
        }
        if let Some(builtin) = builtin_fixtures().into_iter().find(|b| b.id == profile.id)
            && serde_json::to_value(&builtin).ok() == serde_json::to_value(&profile).ok()
        {
            return self.reset(&profile.id);
        }

        if let Some(dir) = &self.dir {
            let json = serde_json::to_string_pretty(&profile).map_err(|e| e.to_string())?;
            write_atomic(&profile_path(dir, &profile.id), (json + "\n").as_bytes())
                .map_err(|e| format!("Fixture-Bibliothek: {e}"))?;
        }
        self.user.insert(profile.id.clone(), profile);
        Ok(())
    }

    /// Removes the user's copy of a profile: a customized built-in falls back
    /// to its original, a user profile is deleted.
    pub fn reset(&mut self, id: &str) -> Result<(), String> {
        if let Some(dir) = &self.dir {
            let path = profile_path(dir, id);
            if path.exists() {
                fs::remove_file(&path).map_err(|e| format!("Fixture-Bibliothek: {e}"))?;
            }
        }
        self.user.remove(id);
        Ok(())
    }

    /// Adopts profiles embedded in older projects or imported bundles that the
    /// library does not know yet. Known ids (built-in or user) are left alone,
    /// so outdated project copies never shadow the library version.
    pub fn adopt_missing(&mut self, profiles: &[FixtureProfile]) -> Vec<String> {
        let mut adopted = Vec::new();
        for profile in profiles {
            if is_builtin(&profile.id) || self.user.contains_key(&profile.id) {
                continue;
            }
            // Not re-validated: legacy data is kept as-is rather than dropped.
            match self.store(profile.clone()) {
                Ok(()) => adopted.push(profile.id.clone()),
                Err(err) => eprintln!("Beamline: could not adopt fixture {}: {err}", profile.id),
            }
        }
        adopted
    }
}

fn profile_path(dir: &Path, id: &str) -> PathBuf {
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    dir.join(format!("{}.json", safe.trim_matches('.')))
}

/// Structural checks so a broken profile can never reach the DMX codec.
pub fn validate_profile(profile: &FixtureProfile) -> Result<(), String> {
    if profile.id.trim().is_empty() {
        return Err("Profil-ID darf nicht leer sein.".to_string());
    }
    if profile.name.trim().is_empty() {
        return Err("Profilname darf nicht leer sein.".to_string());
    }
    if profile.modes.is_empty() {
        return Err("Ein Profil braucht mindestens einen Modus.".to_string());
    }
    for (idx, mode) in profile.modes.iter().enumerate() {
        if mode.name.trim().is_empty() {
            return Err(format!("Modus {} hat keinen Namen.", idx + 1));
        }
        let label = &mode.name;
        if profile.modes[..idx].iter().any(|m| m.name == mode.name) {
            return Err(format!("Modusname '{label}' ist doppelt."));
        }
        if mode.channel_count == 0 || mode.channel_count > 512 {
            return Err(format!("Modus '{label}': Kanalanzahl muss 1–512 sein."));
        }
        let mut used = vec![false; mode.channel_count as usize];
        for ch in &mode.channels {
            for offset in std::iter::once(ch.offset).chain(ch.fine_offset) {
                let Some(slot) = used.get_mut(offset as usize) else {
                    return Err(format!(
                        "Modus '{label}', Kanal '{}': Kanal {} liegt außerhalb von 1–{}.",
                        ch.name,
                        offset + 1,
                        mode.channel_count
                    ));
                };
                if *slot {
                    return Err(format!(
                        "Modus '{label}': Kanal {} ist mehrfach belegt.",
                        offset + 1
                    ));
                }
                *slot = true;
            }
            if ch.role == ChannelRole::ColorWheel
                && ch.color_wheel_slots.iter().any(|s| s.dmx_start > s.dmx_end)
            {
                return Err(format!(
                    "Modus '{label}', Kanal '{}': Farbrad-Slot mit Start > Ende.",
                    ch.name
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_profiles_parse_and_validate() {
        let builtins = builtin_fixtures();
        assert_eq!(builtins.len(), BUILTIN_SOURCES.len());
        for (profile, (file, _)) in builtins.iter().zip(BUILTIN_SOURCES) {
            assert_eq!(format!("{}.json", profile.id), *file, "file name must match id");
            validate_profile(profile).unwrap_or_else(|e| panic!("{}: {e}", profile.id));
        }
    }

    #[test]
    fn user_overrides_builtin_and_reset_restores_it() {
        let dir = std::env::temp_dir().join(format!("beamline-lib-{}", uuid::Uuid::new_v4()));
        let mut lib = FixtureLibrary::open(dir.clone());
        let original = builtin_fixtures()[0].clone();

        let mut custom = original.clone();
        custom.physical.pan_range_deg = 123.0;
        lib.save(custom).unwrap();
        assert_eq!(lib.origins()[&original.id], FixtureOrigin::Customized);
        assert_eq!(lib.profiles()[0].physical.pan_range_deg, 123.0);

        // Persisted and picked up again on reopen.
        let lib2 = FixtureLibrary::open(dir.clone());
        assert_eq!(lib2.profiles()[0].physical.pan_range_deg, 123.0);

        // Saving the unmodified built-in drops the override.
        lib.save(original.clone()).unwrap();
        assert_eq!(lib.origins()[&original.id], FixtureOrigin::Builtin);
        assert!(FixtureLibrary::open(dir.clone()).user.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adopt_missing_ignores_known_ids() {
        let mut lib = FixtureLibrary::in_memory();
        let mut stale_builtin = builtin_fixtures()[0].clone();
        stale_builtin.name = "Old copy".into();
        let mut own = builtin_fixtures()[1].clone();
        own.id = "acme-spot".into();

        let adopted = lib.adopt_missing(&[stale_builtin, own]);
        assert_eq!(adopted, vec!["acme-spot".to_string()]);
        assert_ne!(lib.profiles()[0].name, "Old copy");
        assert_eq!(lib.origins()["acme-spot"], FixtureOrigin::User);
    }

    #[test]
    fn validation_rejects_out_of_range_and_duplicate_channels() {
        let mut p = builtin_fixtures()[0].clone();
        p.modes[0].channels[0].offset = p.modes[0].channel_count;
        assert!(validate_profile(&p).is_err());

        let mut p = builtin_fixtures()[0].clone();
        let first = p.modes[0].channels[0].offset;
        p.modes[0].channels[1].offset = first;
        p.modes[0].channels[1].fine_offset = None;
        assert!(validate_profile(&p).is_err());
    }
}
