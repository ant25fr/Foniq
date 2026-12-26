//! The small files a producer keeps, edits by hand, shares and loses: the
//! preferences, a theme, a rack, a Grid patch, a drum kit, the plugin list and
//! a MIDI file dropped on the timeline. Each is damaged by bytes and by values
//! set far out of range, then read the way the app reads it: a file is read
//! into something sound, or refused with a message. A panic is never an answer.
//!
//! `FONIQ_FUZZ_SEEDS=20000 cargo test -p foniq-ui --lib user_files_fuzz --release`
//! runs a longer pass; `FONIQ_FUZZ_FIRST` is the first seed (default 1). Every
//! failure prints its target and seed.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use serde_json::Value;

use super::damaged_project_fuzz_tests::{damage, Rng};

const SEEDS: u64 = 300;

fn seed_range() -> std::ops::RangeInclusive<u64> {
    let number = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let first = number("FONIQ_FUZZ_FIRST", 1);
    first..=first.saturating_add(number("FONIQ_FUZZ_SEEDS", SEEDS).saturating_sub(1))
}

/// `bytes` with a few wounds, as a bad disk, a cut-off download or a hex
/// editor leaves them.
fn wound(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for _ in 0..1 + rng.below(4) {
        if out.is_empty() {
            break;
        }
        let at = rng.below(out.len());
        match rng.below(6) {
            0 => out.truncate(at),
            1 => out[at] ^= 1 << rng.below(8),
            2 => out[at] = rng.next() as u8,
            3 => {
                let end = (at + 1 + rng.below(16)).min(out.len());
                out.drain(at..end);
            }
            4 => {
                let end = (at + 1 + rng.below(16)).min(out.len());
                let piece = out[at..end].to_vec();
                out.splice(at..at, piece);
            }
            _ => {
                let junk: Vec<u8> = (0..rng.below(16)).map(|_| rng.next() as u8).collect();
                out.splice(at..at, junk);
            }
        }
    }
    out
}

/// A document damaged: some of its numbers set to extremes, or its bytes
/// wounded.
fn damaged(original: &Value, rng: &mut Rng) -> Vec<u8> {
    if rng.below(2) == 0 {
        let mut value = original.clone();
        for _ in 0..1 + rng.below(5) {
            damage(&mut value, rng);
        }
        if rng.below(4) == 0 {
            // A whole value of another type, where a number or a list was.
            if let Value::Object(map) = &mut value {
                let keys: Vec<String> = map.keys().cloned().collect();
                if let Some(key) = keys.get(rng.below(keys.len())) {
                    let other = [
                        Value::Null,
                        Value::Bool(true),
                        Value::String("x".into()),
                        serde_json::json!([]),
                        serde_json::json!({}),
                        serde_json::json!(-1),
                        serde_json::json!(1.0e300),
                    ][rng.below(7)]
                    .clone();
                    map.insert(key.clone(), other);
                }
            }
        }
        serde_json::to_vec(&value).unwrap_or_default()
    } else {
        wound(
            &serde_json::to_vec_pretty(original).unwrap_or_default(),
            rng,
        )
    }
}

/// What reading one kind of file does with `bytes`, written to `directory`:
/// `Ok(true)` when it was taken, `Ok(false)` when it was refused.
type Target = fn(&Path, &[u8]) -> Result<bool, String>;

/// What was read can be saved, and what is saved reads back: a number too
/// large for its field reads as infinity, which is saved as `null`.
fn reloads<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> Result<(), String> {
    let saved = serde_json::to_vec(value).map_err(|e| format!("does not save: {e}"))?;
    serde_json::from_slice::<T>(&saved)
        .map(drop)
        .map_err(|e| format!("what it saved does not load: {e}"))
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("a file in a temporary folder");
}

fn preferences(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    let path = directory.join("settings.json");
    write(&path, bytes);
    let (settings, _) = crate::ui_settings::UiSettings::read(&path);
    // What it read must be what it could save and read again.
    let saved = serde_json::to_vec(&settings).map_err(|e| format!("does not save: {e}"))?;
    serde_json::from_slice::<crate::ui_settings::UiSettings>(&saved)
        .map_err(|e| format!("what it saved does not load: {e}"))?;
    Ok(serde_json::from_slice::<crate::ui_settings::UiSettings>(bytes).is_ok())
}

fn theme(_: &Path, bytes: &[u8]) -> Result<bool, String> {
    match std::str::from_utf8(bytes)
        .map_err(|e| e.to_string())
        .and_then(crate::themes::read_theme)
    {
        Ok(palette) => {
            // Not taken into use: the palette is global, and other tests draw with it.
            let _ = (palette.control(), palette.lane(), palette.text_surfaces());
            reloads(&palette)?;
            Ok(true)
        }
        Err(_) => Ok(false),
    }
}

fn rack(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    let path = directory.join("Fuzzed.foniqrack");
    write(&path, bytes);
    match crate::domains::rack_presets::read(&path) {
        Ok(preset) => {
            reloads(&preset)?;
            Ok(true)
        }
        Err(_) => Ok(false),
    }
}

fn grid(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    let path = directory.join("Fuzzed.foniqgrid");
    write(&path, bytes);
    let mut taken = false;
    for effect in [false, true] {
        if let Ok(patch) = super::grid_presets::read_patch(&path, effect) {
            reloads(&patch)?;
            taken = true;
        }
    }
    Ok(taken)
}

fn kit(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    write(&directory.join(foniq_core::drum_kit::KIT_FILE), bytes);
    Ok(super::drum_kits::read_kit_folder(directory, 48_000).is_ok())
}

fn plugin_list(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    let path = directory.join("plugins.json");
    write(&path, bytes);
    let settings = foniq_plugin_host::settings::PluginSettings::load_from(&path);
    reloads(&settings)?;
    Ok(serde_json::from_slice::<foniq_plugin_host::settings::PluginSettings>(bytes).is_ok())
}

/// The shortcut overrides kept in the preferences: read, then used the way the
/// key handler and Settings → Shortcuts use them (a lookup per combo, a
/// rebind), and saved back.
fn shortcuts(directory: &Path, bytes: &[u8]) -> Result<bool, String> {
    use crate::shortcuts::{KeyCombo, ShortcutAction, Shortcuts};
    use iced::keyboard::{Key, Modifiers};
    let path = directory.join("ui.json");
    write(&path, bytes);
    let (settings, _) = crate::ui_settings::UiSettings::read(&path);
    let mut map = Shortcuts::from_overrides(settings.shortcut_overrides.clone());
    for &action in ShortcutAction::ALL {
        for combo in map.combos_for(action) {
            let key = Key::Character(combo.key.as_str().into());
            let mut held = Modifiers::empty();
            if combo.ctrl {
                held |= Modifiers::CTRL;
            }
            if combo.shift {
                held |= Modifiers::SHIFT;
            }
            if combo.alt {
                held |= Modifiers::ALT;
            }
            for on_macos in [false, true] {
                let _ = map.action_for(&key, held, on_macos);
                let _ = map.matches_key(action, &key, held, on_macos);
                let _ = KeyCombo::from_event(&key, held, on_macos);
            }
        }
    }
    // A rebind over whatever was read: the map stays sound and saves.
    let first = ShortcutAction::ALL[0];
    map.set_binding(first, vec![KeyCombo::new("q", true, false, false)]);
    map.set_binding(first, Vec::new());
    serde_json::to_vec(map.overrides()).map_err(|e| format!("does not save: {e}"))?;
    Ok(!settings.shortcut_overrides.is_empty())
}

/// The release's sums and signature, as a damaged download delivers them: a
/// sum is found or not, a signature holds or is refused.
fn release_sums(_: &Path, bytes: &[u8]) -> Result<bool, String> {
    use crate::update_install::{check_sums_signature, sha256_hex, sum_for, sums_required};
    let text = String::from_utf8_lossy(bytes);
    let found = sum_for(&text, "foniq-v1.0.0-windows-x86_64.zip").is_some();
    let _ = (sums_required(&text), sha256_hex(bytes));
    if check_sums_signature(bytes, bytes).is_ok() {
        return Err("damaged sums hold under the release key".into());
    }
    Ok(found)
}

/// A MIDI file read the way a drop reads it, and planned onto the timeline.
fn midi_drop(_: &Path, bytes: &[u8]) -> Result<bool, String> {
    use crate::domains::midi_file_import::{MidiFileImport, MidiFileLayout};
    let Ok(file) = foniq_core::midi_file::MidiFile::read(bytes) else {
        return Ok(false);
    };
    let import = MidiFileImport {
        name: "dropped".into(),
        file,
    };
    for layout in [MidiFileLayout::OneClip, MidiFileLayout::TrackPerFileTrack] {
        for bar in [4.0, 3.0, 0.5] {
            for planned in import.plan(None, 8.0, layout, bar) {
                let clip = &planned.clip;
                for (what, value) in [
                    ("position", clip.position_beats),
                    ("length", clip.duration_beats),
                    ("loop end", clip.loop_end_beats),
                ] {
                    if !value.is_finite() || value < 0.0 {
                        return Err(format!("a planned clip's {what} is {value}"));
                    }
                }
                if clip.duration_beats <= 0.0 {
                    return Err("a planned clip with no length".into());
                }
            }
        }
    }
    let _ = (import.track_names(), import.track_each_summary());
    Ok(true)
}

/// Valid documents of each kind: the damage starts from these.
fn seeds() -> Vec<(&'static str, Target, Vec<Value>)> {
    use foniq_core::rack::{RackChain, RackDevice};
    let json = |value: &dyn erased::ToValue| value.to_value();
    let mut rack_state = foniq_core::rack::RackState::default();
    rack_state.chains[0].devices.push(RackDevice {
        effect_type: foniq_core::effect::EffectType::Saturator,
        params: vec![12.0, 0.5, 0.25],
        bypass: false,
    });
    rack_state.chains.push(RackChain::default());
    let preset = crate::domains::rack_presets::RackPreset {
        name: "Crunch".into(),
        rack: rack_state,
        params: vec![0.5; 4],
    };
    let patch = |effect: bool| super::grid_presets::PatchFile {
        foniq_grid: super::grid_presets::FORMAT_VERSION,
        effect,
        patch: if effect {
            foniq_core::grid::GridPatch::effect()
        } else {
            foniq_core::grid::GridPatch::instrument()
        },
    };
    let pad = |pad: usize, sample: &str| foniq_core::drum_kit::KitPad {
        pad,
        name: format!("Pad {pad}"),
        sample: sample.into(),
        params: vec![0.5, 0.25],
        choke_group: Some(1),
    };
    let drum_kit = foniq_core::drum_kit::DrumKit::new(
        "Kit",
        vec![pad(0, "kick.wav"), pad(1, "snare.wav"), pad(2, "hat.wav")],
    )
    .expect("a valid kit");
    vec![
        (
            "preferences",
            preferences as Target,
            vec![json(&crate::ui_settings::UiSettings::default())],
        ),
        (
            "theme",
            theme as Target,
            crate::themes::builtins()
                .iter()
                .take(4)
                .map(|palette| json(palette))
                .collect(),
        ),
        (
            "shortcuts",
            shortcuts as Target,
            vec![{
                use crate::shortcuts::{KeyCombo, ShortcutAction};
                let mut settings = crate::ui_settings::UiSettings::default();
                settings.shortcut_overrides.insert(
                    ShortcutAction::ALL[0],
                    vec![KeyCombo::new("k", true, false, false)],
                );
                settings.shortcut_overrides.insert(
                    ShortcutAction::ALL[1],
                    vec![
                        KeyCombo::new("Space", false, true, true),
                        KeyCombo::new("f5", false, false, false),
                    ],
                );
                json(&settings)
            }],
        ),
        ("rack", rack as Target, vec![json(&preset)]),
        (
            "grid patch",
            grid as Target,
            vec![json(&patch(false)), json(&patch(true))],
        ),
        ("drum kit", kit as Target, vec![json(&drum_kit)]),
        (
            "plugin list",
            plugin_list as Target,
            vec![json(&foniq_plugin_host::settings::PluginSettings::default())],
        ),
    ]
}

/// `serde_json::to_value` through a trait object, so seeds of many types share a list.
mod erased {
    pub trait ToValue {
        fn to_value(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> ToValue for T {
        fn to_value(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
}

fn attempt(
    name: &str,
    target: Target,
    directory: &Path,
    bytes: &[u8],
    seed: u64,
) -> Result<bool, String> {
    match catch_unwind(AssertUnwindSafe(|| target(directory, bytes))) {
        Err(_) => Err(format!("{name} seed {seed}: panic")),
        Ok(Err(why)) => Err(format!("{name} seed {seed}: {why}")),
        Ok(Ok(taken)) => Ok(taken),
    }
}

#[test]
fn the_undamaged_originals_are_taken() {
    let directory = tempfile::tempdir().unwrap();
    for (name, target, documents) in seeds() {
        for document in documents {
            let bytes = serde_json::to_vec_pretty(&document).unwrap();
            let taken = attempt(name, target, directory.path(), &bytes, 0)
                .unwrap_or_else(|why| panic!("{why}"));
            assert!(taken, "{name}: the undamaged file was refused");
        }
    }
}

#[test]
fn damaged_user_files_are_read_or_refused_never_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let kinds = seeds();
    let (mut taken, mut refused, mut failures) = (0_usize, 0_usize, Vec::new());
    for seed in seed_range() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for (name, target, documents) in &kinds {
            let original = &documents[rng.below(documents.len())];
            let bytes = damaged(original, &mut rng);
            match attempt(name, *target, directory.path(), &bytes, seed) {
                Ok(true) => taken += 1,
                Ok(false) => refused += 1,
                Err(why) => failures.push(why),
            }
            // A file set aside by the app is cleared away with the rest.
            if let Ok(entries) = std::fs::read_dir(directory.path()) {
                for entry in entries.flatten() {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
    // Refusing everything, or taking everything, would pass for the wrong reason.
    assert!(
        taken > 0 && refused > 0,
        "{taken} taken, {refused} refused: the damage is too blunt or too light"
    );
    assert!(
        failures.is_empty(),
        "{} damaged files failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The update: a damaged sums file, and a damaged package installed over a
/// portable folder. The sums never pass for signed, the package is installed
/// or refused, and a refused one leaves the running files as they were and no
/// unpacking folder behind.
#[test]
fn a_damaged_update_is_refused_and_leaves_the_install_as_it_was() {
    use crate::update_install::{install, InstallKind};
    let package = |files: &[(&str, &[u8])]| {
        let mut bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
            let options = zip::write::SimpleFileOptions::default();
            for (name, content) in files {
                writer.start_file(*name, options).unwrap();
                std::io::Write::write_all(&mut writer, content).unwrap();
            }
            writer.finish().unwrap();
        }
        bytes
    };
    let originals = [
        package(&[
            ("foniq-v9.0.0-windows-x86_64/foniq.exe", b"new program"),
            ("foniq-v9.0.0-windows-x86_64/README.md", b"readme"),
        ]),
        package(&[
            ("foniq-v9.0.0-windows-x86_64/foniq.exe", b"new program"),
            ("foniq-v9.0.0-windows-x86_64/lib/a.dll", &[7_u8; 3000]),
        ]),
    ];
    let sums: &[&[u8]] = &[
        b"ab12  foniq-v1.0.0-windows-x86_64.zip\ncd34 *other.zip\n",
        b"",
        b"\xff\xfe not text",
    ];
    let (mut installed, mut refused, mut failures) = (0_usize, 0_usize, Vec::new());
    let directory = tempfile::tempdir().unwrap();
    for seed in seed_range() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);

        let text = wound(sums[rng.below(sums.len())], &mut rng);
        match catch_unwind(AssertUnwindSafe(|| release_sums(directory.path(), &text))) {
            Err(_) => failures.push(format!("sums seed {seed}: panic")),
            Ok(Err(why)) => failures.push(format!("sums seed {seed}: {why}")),
            Ok(Ok(_)) => {}
        }

        let folder = directory.path().join("FONIQ");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("foniq.exe"), b"old program").unwrap();
        std::fs::write(folder.join("mine.foniq"), b"my project").unwrap();
        let bytes = wound(&originals[rng.below(originals.len())], &mut rng);
        let kind = InstallKind::WindowsPortable {
            folder: folder.clone(),
        };
        let exe = folder.join("foniq.exe");
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            install(&kind, &exe, "foniq.zip", &bytes, "9.0.0".into())
        }));
        match outcome {
            Err(_) => failures.push(format!("package seed {seed}: panic")),
            Ok(Ok(_)) => installed += 1,
            Ok(Err(_)) => {
                refused += 1;
                if std::fs::read(&exe).ok().as_deref() != Some(b"old program".as_slice()) {
                    failures.push(format!(
                        "package seed {seed}: refused, yet foniq.exe changed"
                    ));
                }
            }
        }
        if std::fs::read(folder.join("mine.foniq")).ok().as_deref()
            != Some(b"my project".as_slice())
        {
            failures.push(format!(
                "package seed {seed}: the user's project was touched"
            ));
        }
        if folder.join(".foniq-update").exists() {
            failures.push(format!(
                "package seed {seed}: the unpacking folder was left"
            ));
        }
    }
    assert!(
        installed > 0 && refused > 0,
        "{installed} installed, {refused} refused: the damage is too blunt or too light"
    );
    assert!(
        failures.is_empty(),
        "{} damaged updates failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// MIDI files damaged by bytes and dropped on the timeline: the planned clips
/// make sense whatever the file said.
#[test]
fn damaged_midi_files_dropped_on_the_timeline_plan_sound_clips() {
    use foniq_core::midi::MidiNote;
    use foniq_core::midi_file::{write, MidiExportTrack};
    let notes = |count: u32| -> Vec<MidiNote> {
        (0..count)
            .map(|i| MidiNote {
                pitch: 40 + (i % 40) as u8,
                velocity: 100,
                start_beat: f64::from(i) * 0.75,
                duration_beats: 0.5,
                play: Default::default(),
            })
            .collect()
    };
    let track = |name: &str, drums: bool, count: u32| MidiExportTrack {
        name: name.into(),
        notes: notes(count),
        controllers: Vec::new(),
        drums,
    };
    let originals = [
        write(&[track("Lead", false, 16)], 120.0).unwrap(),
        write(&[track("Lead", false, 16), track("Kit", true, 24)], 90.0).unwrap(),
    ];
    let directory = tempfile::tempdir().unwrap();
    let mut failures = Vec::new();
    for seed in seed_range() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let bytes = wound(&originals[rng.below(originals.len())], &mut rng);
        if let Err(why) = attempt("midi drop", midi_drop, directory.path(), &bytes, seed) {
            failures.push(why);
        }
    }
    assert!(
        failures.is_empty(),
        "{} dropped files failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
