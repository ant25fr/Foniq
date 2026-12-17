use std::path::Path;

use crate::format::{PluginCategory, PluginFormat, PluginId};
use crate::info::PluginInfo;

/// Scan a `.vst3` bundle for plugin metadata.
pub fn scan_vst3(path: &Path) -> Result<Vec<PluginInfo>, String> {
    let result = std::panic::catch_unwind(|| scan_vst3_inner(path));
    match result {
        Ok(r) => r,
        Err(_) => Err(format!("Panic while scanning VST3 plugin: {path:?}")),
    }
}

fn scan_vst3_inner(path: &Path) -> Result<Vec<PluginInfo>, String> {
    let module_path = find_vst3_module(path)?;

    // SAFETY: loading a plugin bundle runs its initialisers; the user asked for this plugin,
    // and the path was resolved by `find_vst3_module`.
    let lib = unsafe {
        libloading::Library::new(&module_path)
            .map_err(|e| format!("Failed to load VST3 module: {e}"))?
    };
    let lib = super::module::Vst3Module::init(lib, path)?;

    // GetPluginFactory returns a raw COM pointer to IPluginFactory.
    // We call through the vtable directly since the vst3 crate's traits require smart pointers.
    type GetFactoryFn = unsafe extern "system" fn() -> *mut std::ffi::c_void;

    // SAFETY: `GetPluginFactory` is the entry point every VST3 module exports, with this
    // signature in the VST3 ABI; the symbol stays valid while `lib` is loaded.
    let get_factory: libloading::Symbol<'_, GetFactoryFn> = unsafe {
        lib.get(b"GetPluginFactory\0")
            .map_err(|e| format!("No GetPluginFactory: {e}"))?
    };

    // SAFETY: the entry point takes no argument and returns the module's factory, or null
    // (checked just below).
    let factory_ptr = unsafe { get_factory() };
    if factory_ptr.is_null() {
        return Err("GetPluginFactory returned null".into());
    }

    // IPluginFactory vtable layout (COM):
    //   [0] queryInterface
    //   [1] addRef
    //   [2] release
    //   [3] getFactoryInfo
    //   [4] countClasses
    //   [5] getClassInfo
    //   [6] createInstance
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    let vtbl_ptr = unsafe { *(factory_ptr as *const *const *const std::ffi::c_void) };

    // countClasses() -> int32
    type CountClassesFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let count_classes: CountClassesFn = unsafe { std::mem::transmute(*vtbl_ptr.add(4)) };
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    let count = unsafe { count_classes(factory_ptr) } as usize;

    // getClassInfo(index: int32, info: *mut PClassInfo) -> tresult
    type GetClassInfoFn =
        unsafe extern "system" fn(*mut std::ffi::c_void, i32, *mut PClassInfoRaw) -> i32;
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let get_class_info: GetClassInfoFn = unsafe { std::mem::transmute(*vtbl_ptr.add(5)) };

    // PClassInfo2 carries the VST3 subcategory string that distinguishes
    // instruments from effects. The base PClassInfo has no equivalent field.
    type QueryInterfaceFn = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const u8,
        *mut *mut std::ffi::c_void,
    ) -> i32;
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let query_interface: QueryInterfaceFn = unsafe { std::mem::transmute(*vtbl_ptr) };
    let mut factory2: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    let has_factory2 = unsafe {
        query_interface(
            factory_ptr,
            vst3::Steinberg::IPluginFactory2_iid.as_ptr().cast(),
            &mut factory2,
        ) == 0
            && !factory2.is_null()
    };
    type GetClassInfo2Fn =
        unsafe extern "system" fn(*mut std::ffi::c_void, i32, *mut PClassInfo2Raw) -> i32;
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    let get_class_info2: Option<GetClassInfo2Fn> = has_factory2.then(|| unsafe {
        let factory2_vtbl = *(factory2 as *const *const *const std::ffi::c_void);
        std::mem::transmute(*factory2_vtbl.add(7))
    });

    let mut results = Vec::new();

    for i in 0..count {
        let mut info = PClassInfoRaw::zeroed();
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let hr = unsafe { get_class_info(factory_ptr, i as i32, &mut info) };
        if hr != 0 {
            continue;
        }

        let name = cstr_from_fixed(&info.name);
        let category_str = cstr_from_fixed(&info.category);

        let uid = format!(
            "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}",
            info.cid[0], info.cid[1], info.cid[2], info.cid[3],
            info.cid[4], info.cid[5], info.cid[6], info.cid[7],
            info.cid[8], info.cid[9], info.cid[10], info.cid[11],
            info.cid[12], info.cid[13], info.cid[14], info.cid[15],
        );

        // Only include audio module components
        let is_audio = category_str == "Audio Module Class";
        if !is_audio {
            continue;
        }

        let (category, vendor) = get_class_info2
            .and_then(|get_class_info2| {
                let mut info2 = PClassInfo2Raw::zeroed();
                // SAFETY: the call goes through the vtable of a live COM object this code owns
                // a reference to, on the thread that created it, with arguments valid for the
                // call.
                (unsafe { get_class_info2(factory2, i as i32, &mut info2) } == 0).then(|| {
                    (
                        category_from_subcategories(&cstr_from_fixed(&info2.subcategories)),
                        cstr_from_fixed(&info2.vendor),
                    )
                })
            })
            .unwrap_or((PluginCategory::Effect, String::new()));

        results.push(PluginInfo {
            id: PluginId {
                format: PluginFormat::Vst3,
                uid,
            },
            name: name.clone(),
            vendor,
            category,
            format: PluginFormat::Vst3,
            path: path.to_path_buf(),
        });
    }

    // Release the queried IPluginFactory2 reference, then the base factory.
    type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
    if has_factory2 {
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let factory2_vtbl = unsafe { *(factory2 as *const *const *const std::ffi::c_void) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let release_factory2: ReleaseFn = unsafe { std::mem::transmute(*factory2_vtbl.add(2)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { release_factory2(factory2) };
    }
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let release: ReleaseFn = unsafe { std::mem::transmute(*vtbl_ptr.add(2)) };
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    unsafe { release(factory_ptr) };

    // Drop the library so the OS fully unloads it and resets all statics.
    // Leaking via mem::forget can poison plugins that use one-shot init guards.
    drop(lib);

    Ok(results)
}

/// Raw PClassInfo matching VST3 C layout.
#[repr(C)]
pub(crate) struct PClassInfoRaw {
    pub cid: [u8; 16],
    pub cardinality: i32,
    pub category: [u8; 32],
    pub name: [u8; 64],
}

impl PClassInfoRaw {
    pub fn zeroed() -> Self {
        Self {
            cid: [0; 16],
            cardinality: 0,
            category: [0; 32],
            name: [0; 64],
        }
    }
}

/// The subcategory text of the class `cid`, where the factory gives one.
///
/// # Safety
/// `factory` must be a valid IPluginFactory pointer.
pub(super) unsafe fn subcategories(
    factory: *mut std::ffi::c_void,
    cid: &[u8; 16],
) -> Option<String> {
    use std::ffi::c_void;
    let vtable = *(factory as *const *const *const c_void);
    let query: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32 =
        std::mem::transmute(*vtable);
    let mut factory2: *mut c_void = std::ptr::null_mut();
    if query(
        factory,
        vst3::Steinberg::IPluginFactory2_iid.as_ptr().cast(),
        &mut factory2,
    ) != 0
        || factory2.is_null()
    {
        return None;
    }
    let count: unsafe extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*vtable.add(4));
    let vtable2 = *(factory2 as *const *const *const c_void);
    let info: unsafe extern "system" fn(*mut c_void, i32, *mut PClassInfo2Raw) -> i32 =
        std::mem::transmute(*vtable2.add(7));
    let found = (0..count(factory)).find_map(|index| {
        let mut class = PClassInfo2Raw::zeroed();
        (info(factory2, index, &mut class) == 0 && class.cid == *cid)
            .then(|| cstr_from_fixed(&class.subcategories))
    });
    let release: unsafe extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(*vtable2.add(2));
    release(factory2);
    found
}

/// Raw PClassInfo2 matching the VST3 C layout. Its subcategories are the only
/// portable way for a host to distinguish an instrument from an insert effect.
#[repr(C)]
struct PClassInfo2Raw {
    cid: [u8; 16],
    cardinality: i32,
    category: [u8; 32],
    name: [u8; 64],
    class_flags: u32,
    subcategories: [u8; 128],
    vendor: [u8; 64],
    version: [u8; 64],
    sdk_version: [u8; 64],
}

impl PClassInfo2Raw {
    fn zeroed() -> Self {
        // SAFETY: this C struct holds only integers and byte arrays, for which all-zero is a
        // valid value.
        unsafe { std::mem::zeroed() }
    }
}

/// Find the shared library of a `.vst3` plugin: inside its bundle folder, or
/// on Windows the file itself when the plugin is a single library.
pub(crate) fn find_vst3_module(bundle_path: &Path) -> Result<std::path::PathBuf, String> {
    #[cfg(target_os = "windows")]
    if bundle_path.is_file() {
        return Ok(bundle_path.to_path_buf());
    }

    #[cfg(target_os = "linux")]
    {
        let arch_dir = bundle_path.join("Contents").join("x86_64-linux");
        if arch_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&arch_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().is_some_and(|e| e == "so") {
                        return Ok(p);
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    return crate::macos_bundle::executable(bundle_path);

    #[cfg(target_os = "windows")]
    {
        let win_dir = bundle_path.join("Contents").join("x86_64-win");
        if win_dir.exists() {
            if let Ok(entries) = std::fs::read_dir(&win_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().is_some_and(|e| e == "vst3") {
                        return Ok(p);
                    }
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    Err(format!(
        "Could not find module binary in VST3 bundle: {bundle_path:?}"
    ))
}

fn cstr_from_fixed(buf: &[u8]) -> String {
    let bytes: Vec<u8> = buf.iter().take_while(|&&b| b != 0).copied().collect();
    String::from_utf8_lossy(&bytes).to_string()
}

fn category_from_subcategories(subcategories: &str) -> PluginCategory {
    let mut is_effect = false;
    let mut is_instrument = false;
    for category in subcategories.split('|') {
        match category.trim() {
            "Fx" => is_effect = true,
            "Instrument" => is_instrument = true,
            _ => {}
        }
    }
    match (is_effect, is_instrument) {
        (true, true) => PluginCategory::Both,
        (_, true) => PluginCategory::Instrument,
        _ => PluginCategory::Effect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vst3_instrument_subcategories_select_the_track_instrument_slot() {
        assert_eq!(
            category_from_subcategories("Instrument|Synth"),
            PluginCategory::Instrument
        );
        assert_eq!(
            category_from_subcategories("Instrument|Sampler"),
            PluginCategory::Instrument
        );
        assert_eq!(
            category_from_subcategories("Fx|Instrument"),
            PluginCategory::Both
        );
    }

    #[test]
    fn vst3_effect_subcategories_remain_effects() {
        assert_eq!(
            category_from_subcategories("Fx|Reverb"),
            PluginCategory::Effect
        );
        assert_eq!(category_from_subcategories(""), PluginCategory::Effect);
    }
}
