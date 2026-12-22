//! The one file with `unsafe`: llama.cpp's public `ggml-backend.h` and
//! `ggml-vulkan.h` functions, loaded from the model server's own folder
//! (S-12.5).

#![expect(
    unsafe_code,
    reason = "S-12.5 asks llama.cpp's public ggml-backend.h and ggml-vulkan.h APIs for Vulkan device memory through libloading; all FFI is in this file"
)]

use super::Device;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type RegFn = unsafe extern "C" fn() -> *mut c_void;
type CountFn = unsafe extern "C" fn(*mut c_void) -> usize;
type GetFn = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
type TextFn = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type MemoryFn = unsafe extern "C" fn(*mut c_void, *mut usize, *mut usize);
type TypeFn = unsafe extern "C" fn(*mut c_void) -> c_int;

/// `GGML_BACKEND_DEVICE_TYPE_IGPU` in `ggml-backend.h`.
const IGPU: c_int = 2;

/// The loaded libraries, kept open in unload order (S-12.5).
///
/// Field order matters: Rust drops struct fields in declaration order, so
/// `vulkan` (ggml-vulkan) unloads before `base` (ggml-base), which it
/// depends on. Loading still opens `base` first so ggml-vulkan's symbols
/// resolve against it.
struct Loaded<L> {
    /// The Vulkan backend library; unloads first.
    vulkan: L,
    /// The base library; unloads after the Vulkan backend that depends on it.
    base: L,
}

/// The two loaded libraries, kept open while they are asked.
type Libs = Loaded<libloading::Library>;

/// Runs the probe for the model server's folder `folder`, printing one
/// line per device and exiting.
pub(crate) fn run(folder: &Path) -> ExitCode {
    silence_dialogs();
    let libs = match load(folder) {
        Ok(libs) => libs,
        Err(error) => {
            eprintln!("the Vulkan libraries could not be loaded: {error}");
            return ExitCode::FAILURE;
        }
    };
    match devices(&libs) {
        Ok(found) => {
            for device in &found {
                println!("{}", super::device_line(device));
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("the Vulkan devices could not be read: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Turns off Windows' error dialog for a failed library load (S-12.2).
fn silence_dialogs() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode,
        };
        // SAFETY: SetErrorMode only sets this process's error-mode bits;
        // the two constants are valid bits of its mask.
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
        }
    }
}

/// Loads `ggml-base` and `ggml-vulkan` from `folder` only.
fn load(folder: &Path) -> Result<Libs, String> {
    let folder = folder
        .canonicalize()
        .map_err(|error| format!("{}: {error}", folder.display()))?;
    #[cfg(windows)]
    {
        use libloading::os::windows::{
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library,
        };
        const FLAGS: u32 = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
        let base = canonical_in(&folder, &folder.join("ggml-base.dll"))?;
        let vulkan = canonical_in(&folder, &folder.join("ggml-vulkan.dll"))?;
        // SAFETY: both paths are canonical absolute files in the model
        // server's folder; Library keeps each handle open for the calls
        // below, and the flags keep the system loader out of PATH.
        let base =
            unsafe { Library::load_with_flags(&base, FLAGS) }.map_err(|error| error.to_string())?;
        // SAFETY: as above, for ggml-vulkan, loaded after ggml-base.
        let vulkan = unsafe { Library::load_with_flags(&vulkan, FLAGS) }
            .map_err(|error| error.to_string())?;
        Ok(Loaded {
            vulkan: vulkan.into(),
            base: base.into(),
        })
    }
    #[cfg(not(windows))]
    {
        let base = find(&folder, "ggml-base")?;
        let vulkan = find(&folder, "ggml-vulkan")?;
        // SAFETY: canonical absolute paths in the model server's folder;
        // Library keeps each handle open for the calls below, and base is
        // loaded first so vulkan's dependency on it resolves there.
        let base = unsafe { libloading::Library::new(&base) }.map_err(|e| e.to_string())?;
        // SAFETY: as above, for ggml-vulkan loaded after ggml-base.
        let vulkan = unsafe { libloading::Library::new(&vulkan) }.map_err(|e| e.to_string())?;
        // Stored with vulkan first so it unloads before base.
        Ok(Loaded { vulkan, base })
    }
}

/// `path`'s canonical form, refused unless it lies in `folder`.
fn canonical_in(folder: &Path, path: &Path) -> Result<PathBuf, String> {
    let real = path
        .canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if real.parent() != Some(folder) {
        return Err(format!(
            "{} is outside {}",
            path.display(),
            folder.display()
        ));
    }
    Ok(real)
}

/// A library of `stem` in `folder`, by its full canonical path only.
#[cfg(not(windows))]
fn find(folder: &Path, stem: &str) -> Result<PathBuf, String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_library_name(name, stem) {
            continue;
        }
        if let Ok(real) = canonical_in(folder, &entry.path())
            && real.is_file()
        {
            found.push((name.to_owned(), real));
        }
    }
    found.sort();
    found
        .into_iter()
        .next()
        .map(|(_, path)| path)
        .ok_or_else(|| format!("no lib{stem} library in {}", folder.display()))
}

/// Whether `name` is `stem`'s library: the exact `.so` or `.dylib` name, or
/// a versioned name beginning with that and a dot (S-12.5).
#[cfg(not(windows))]
fn is_library_name(name: &str, stem: &str) -> bool {
    let so = format!("lib{stem}.so");
    let dylib = format!("lib{stem}.dylib");
    name == so || versioned(name, &so) || name == dylib || versioned(name, &dylib)
}

/// Whether `name` begins with `base` and a dot, with a version of
/// dot-separated non-empty ASCII digit parts after the dot.
#[cfg(not(windows))]
fn versioned(name: &str, base: &str) -> bool {
    name.strip_prefix(base)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|version| {
            version
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        })
}

/// Asks `ggml-vulkan`'s registry for each device's memory, name and type.
fn devices(libs: &Libs) -> Result<Vec<Device>, String> {
    let reg = symbol::<RegFn>(&libs.vulkan, b"ggml_backend_vk_reg\0")?;
    // SAFETY: ggml_backend_vk_reg takes no arguments and returns a
    // registry handle valid while ggml-vulkan stays loaded.
    let registry = unsafe { reg() };
    if registry.is_null() {
        return Err("ggml_backend_vk_reg returned no registry".to_owned());
    }
    let count = symbol::<CountFn>(&libs.base, b"ggml_backend_reg_dev_count\0")?;
    let get = symbol::<GetFn>(&libs.base, b"ggml_backend_reg_dev_get\0")?;
    let name_fn = symbol::<TextFn>(&libs.base, b"ggml_backend_dev_name\0")?;
    let desc_fn = symbol::<TextFn>(&libs.base, b"ggml_backend_dev_description\0")?;
    let memory = symbol::<MemoryFn>(&libs.base, b"ggml_backend_dev_memory\0")?;
    let type_fn = symbol::<TypeFn>(&libs.base, b"ggml_backend_dev_type\0").ok();
    // SAFETY: registry is live; count reads its device count.
    let total_devices = unsafe { count(registry) };
    let mut devices = Vec::with_capacity(total_devices.min(64));
    for spot in 0..total_devices {
        // SAFETY: spot is below the count just returned; get returns a
        // device handle live while the libraries are loaded.
        let dev = unsafe { get(registry, spot) };
        if dev.is_null() {
            continue;
        }
        let mut free = 0usize;
        let mut total = 0usize;
        // SAFETY: dev is live and the two pointers are valid for writes.
        unsafe { memory(dev, &raw mut free, &raw mut total) };
        // SAFETY: dev is live; name_fn returns a NUL-terminated static
        // string or null.
        let name = unsafe { text(dev, name_fn) };
        // SAFETY: as name_fn; description may be null or empty.
        let described = unsafe { text(dev, desc_fn) };
        let name = match (described, name) {
            (Some(described), _) => described,
            (None, Some(name)) => name,
            (None, None) => format!("Vulkan device {spot}"),
        };
        let integrated = type_fn.and_then(|type_fn| {
            // SAFETY: dev is live; type_fn reads its device type.
            let kind = unsafe { type_fn(dev) };
            match kind {
                1 => Some(false),
                IGPU => Some(true),
                _ => None,
            }
        });
        devices.push(Device {
            index: u32::try_from(spot).unwrap_or(u32::MAX),
            integrated,
            free: u64::try_from(free).unwrap_or(u64::MAX),
            total: u64::try_from(total).unwrap_or(u64::MAX),
            name,
        });
    }
    Ok(devices)
}

/// Gets a function symbol from `library`.
fn symbol<T: Copy>(library: &libloading::Library, name: &[u8]) -> Result<T, String> {
    // SAFETY: name is a NUL-terminated symbol name of a public
    // ggml-backend.h function; the returned symbol is copied out while
    // library stays loaded.
    unsafe { library.get::<T>(name) }
        .map(|symbol| *symbol)
        .map_err(|error| error.to_string())
}

/// Reads the C text `function` gives for `device`, if any and non-empty.
///
/// # Safety
/// `device` must be a live device handle and `function` must return null
/// or a NUL-terminated string valid while the libraries stay loaded.
unsafe fn text(device: *mut c_void, function: TextFn) -> Option<String> {
    // SAFETY: device is live and function is a ggml-backend.h text
    // function, as the caller promises.
    let pointer = unsafe { function(device) };
    if pointer.is_null() {
        return None;
    }
    // SAFETY: pointer is null-checked and the caller promises a
    // NUL-terminated string valid while the libraries stay loaded.
    let text = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .trim()
        .to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::Loaded;

    #[test]
    fn s12_5_ggml_vulkan_unloads_before_ggml_base() {
        use std::cell::RefCell;
        use std::rc::Rc;

        struct Handle {
            name: &'static str,
            dropped: Rc<RefCell<Vec<&'static str>>>,
        }

        impl Drop for Handle {
            fn drop(&mut self) {
                self.dropped.borrow_mut().push(self.name);
            }
        }

        let dropped = Rc::new(RefCell::new(Vec::new()));
        let loaded = Loaded {
            vulkan: Handle {
                name: "ggml-vulkan",
                dropped: Rc::clone(&dropped),
            },
            base: Handle {
                name: "ggml-base",
                dropped: Rc::clone(&dropped),
            },
        };
        drop(loaded);
        assert_eq!(*dropped.borrow(), vec!["ggml-vulkan", "ggml-base"]);
    }

    #[cfg(not(windows))]
    #[test]
    fn s12_5_only_the_exact_library_or_its_versioned_name_matches() {
        use super::is_library_name;

        for name in [
            "libggml-base.so",
            "libggml-base.so.1",
            "libggml-base.so.0.0.0",
            "libggml-base.so.1.2.3",
            "libggml-base.dylib",
            "libggml-base.dylib.1",
            "libggml-base.dylib.0.1",
        ] {
            assert!(is_library_name(name, "ggml-base"), "{name}");
        }
        for name in [
            "libggml-base.so_bak",
            "libggml-base.so.",
            "libggml-base.so..",
            "libggml-base.so.1.",
            "libggml-base.so.1..2",
            "libggml-base.so.dylib",
            "libggml-base.so.1a",
            "libggml-base.so.-1",
            "libggml-base.sox",
            "libggml-base.dylib_bak",
            "libggml-base.dylib.",
            "libggml-base.dylib..1",
            "libggml-base.dll",
            "ggml-base.so",
            "libggml-vulkan.so",
        ] {
            assert!(!is_library_name(name, "ggml-base"), "{name}");
        }
    }
}
