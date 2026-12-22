#![expect(
    unsafe_code,
    reason = "the fake ggml libraries are a Rust cdylib compiled at test runtime that exports llama.cpp's C ABI entry points and writes through the probe's C pointers"
)]

use std::ffi::{c_char, c_int, c_void};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const VARIABLE: &str = "RUNVIL_FAKE_GGML";
static RECORDED: AtomicBool = AtomicBool::new(false);

#[derive(Clone)]
struct Device {
    index: u64,
    integrated: Option<bool>,
    free: u64,
    total: u64,
    name: String,
    description: Option<String>,
}

struct Control {
    devices: Vec<Device>,
    error: String,
    crash: bool,
    delay_ms: u64,
}

impl Control {
    fn empty() -> Self {
        Self {
            devices: Vec::new(),
            error: String::new(),
            crash: false,
            delay_ms: 0,
        }
    }
}

enum Json {
    Null,
    Bool(bool),
    Num(u64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn field(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Json::Str(text) => Some(text),
            _ => None,
        }
    }

    fn number(&self) -> Option<u64> {
        match self {
            Json::Num(number) => Some(*number),
            _ => None,
        }
    }

    fn truth(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn skip_space(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_space();
        self.bytes.get(self.at).copied()
    }

    fn word(&mut self, word: &str) -> Option<()> {
        self.skip_space();
        let end = self.at.checked_add(word.len())?;
        if self.bytes.get(self.at..end)? == word.as_bytes() {
            self.at = end;
            Some(())
        } else {
            None
        }
    }

    fn value(&mut self) -> Option<Json> {
        match self.peek()? {
            b'n' => {
                self.word("null")?;
                Some(Json::Null)
            }
            b't' => {
                self.word("true")?;
                Some(Json::Bool(true))
            }
            b'f' => {
                self.word("false")?;
                Some(Json::Bool(false))
            }
            b'"' => Some(Json::Str(self.string()?)),
            b'[' => self.array(),
            b'{' => self.object(),
            b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.at += 1;
        let mut out = Vec::new();
        loop {
            let byte = *self.bytes.get(self.at)?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let escape = *self.bytes.get(self.at)?;
                    self.at += 1;
                    match escape {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let end = self.at.checked_add(4)?;
                            let digits = self.bytes.get(self.at..end)?;
                            self.at = end;
                            let text = std::str::from_utf8(digits).ok()?;
                            let code = u32::from_str_radix(text, 16).ok()?;
                            let ch = char::from_u32(code)?;
                            let mut buffer = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                        }
                        _ => return None,
                    }
                }
                other => out.push(other),
            }
        }
    }

    fn number(&mut self) -> Option<Json> {
        self.skip_space();
        let start = self.at;
        while matches!(self.bytes.get(self.at), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        let digits = std::str::from_utf8(self.bytes.get(start..self.at)?).ok()?;
        digits.parse().ok().map(Json::Num)
    }

    fn array(&mut self) -> Option<Json> {
        if self.peek()? != b'[' {
            return None;
        }
        self.at += 1;
        let mut items = Vec::new();
        if self.peek()? == b']' {
            self.at += 1;
            return Some(Json::Arr(items));
        }
        loop {
            items.push(self.value()?);
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Some(Json::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn object(&mut self) -> Option<Json> {
        if self.peek()? != b'{' {
            return None;
        }
        self.at += 1;
        let mut entries = Vec::new();
        if self.peek()? == b'}' {
            self.at += 1;
            return Some(Json::Obj(entries));
        }
        loop {
            if self.peek()? != b'"' {
                return None;
            }
            let key = self.string()?;
            if self.peek()? != b':' {
                return None;
            }
            self.at += 1;
            let value = self.value()?;
            entries.push((key, value));
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(Json::Obj(entries));
                }
                _ => return None,
            }
        }
    }
}

fn parse_control(text: &str) -> Option<Control> {
    let json = Parser::new(text).value()?;
    let mut control = Control::empty();
    if let Some(value) = json.field("delay_ms").and_then(Json::number) {
        control.delay_ms = value;
    }
    if let Some(value) = json.field("crash").and_then(Json::truth) {
        control.crash = value;
    }
    if let Some(value) = json.field("error").and_then(Json::text) {
        control.error = value.to_owned();
    }
    if let Some(Json::Arr(items)) = json.field("devices") {
        for item in items {
            let Some(index) = item.field("index").and_then(Json::number) else {
                continue;
            };
            let Some(name) = item.field("name").and_then(Json::text) else {
                continue;
            };
            let integrated = item.field("integrated").and_then(Json::truth);
            let free = item.field("free").and_then(Json::number).unwrap_or(0);
            let total = item.field("total").and_then(Json::number).unwrap_or(0);
            let description = item.field("description").and_then(Json::text);
            control.devices.push(Device {
                index,
                integrated,
                free,
                total,
                name: name.to_owned(),
                description: description.map(str::to_owned),
            });
        }
    }
    Some(control)
}

fn control_path() -> Option<PathBuf> {
    std::env::var_os(VARIABLE)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn read_control(path: &Path) -> Control {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_control(&text))
        .unwrap_or_else(Control::empty)
}

fn control() -> Control {
    control_path().map_or_else(Control::empty, |path| read_control(&path))
}

fn json_text(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn record_run(path: &Path) {
    let mut name = path.as_os_str().to_os_string();
    name.push(".runs.jsonl");
    let runs = PathBuf::from(name);
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let items: Vec<String> = args.iter().map(|arg| json_text(arg)).collect();
    let line = format!("[{}]", items.join(","));
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&runs)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn registry() -> *mut c_void {
    static HANDLE: u8 = 0;
    std::ptr::addr_of!(HANDLE) as *mut c_void
}

fn device_handle(index: usize) -> *mut c_void {
    index
        .checked_add(1)
        .map_or(std::ptr::null_mut(), |handle| handle as *mut c_void)
}

fn handle_index(device: *mut c_void) -> Option<u64> {
    let raw = device as usize;
    let index = raw.checked_sub(1)?;
    u64::try_from(index).ok()
}

fn device(handle: *mut c_void) -> Option<Device> {
    let index = handle_index(handle)?;
    control()
        .devices
        .into_iter()
        .find(|device| device.index == index)
}

fn text_pointer(text: &str) -> *const c_char {
    std::ffi::CString::new(text)
        .unwrap_or_default()
        .into_raw()
        .cast_const()
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_vk_reg() -> *mut c_void {
    if let Some(path) = control_path() {
        let control = read_control(&path);
        if !RECORDED.swap(true, Ordering::SeqCst) {
            record_run(&path);
        }
        if control.delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(control.delay_ms));
        }
        if control.crash {
            #[cfg(unix)]
            {
                std::process::abort();
            }
            #[cfg(not(unix))]
            {
                std::process::exit(i32::from_ne_bytes(0xC000_0005_u32.to_ne_bytes()));
            }
        }
        if !control.error.is_empty() {
            let mut stderr = std::io::stderr();
            let _ = writeln!(stderr, "{}", control.error);
            let _ = stderr.flush();
            std::process::exit(1);
        }
    }
    registry()
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_reg_dev_count(_registry: *mut c_void) -> usize {
    control()
        .devices
        .iter()
        .filter_map(|device| usize::try_from(device.index).ok())
        .max()
        .map_or(0, |max| max.saturating_add(1))
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_reg_dev_get(_registry: *mut c_void, index: usize) -> *mut c_void {
    let wanted = u64::try_from(index).unwrap_or(u64::MAX);
    if control()
        .devices
        .iter()
        .any(|device| device.index == wanted)
    {
        device_handle(index)
    } else {
        std::ptr::null_mut()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_dev_name(device_handle: *mut c_void) -> *const c_char {
    device(device_handle).map_or(std::ptr::null(), |device| text_pointer(&device.name))
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_dev_description(device_handle: *mut c_void) -> *const c_char {
    match device(device_handle).and_then(|device| device.description) {
        Some(description) => text_pointer(&description),
        None => std::ptr::null(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_dev_memory(
    device_handle: *mut c_void,
    free: *mut usize,
    total: *mut usize,
) {
    let Some(device) = device(device_handle) else {
        return;
    };
    if !free.is_null() {
        // SAFETY: the probe passes a valid pointer for this write.
        unsafe {
            *free = usize::try_from(device.free).unwrap_or(usize::MAX);
        }
    }
    if !total.is_null() {
        // SAFETY: the probe passes a valid pointer for this write.
        unsafe {
            *total = usize::try_from(device.total).unwrap_or(usize::MAX);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ggml_backend_dev_type(device_handle: *mut c_void) -> c_int {
    match device(device_handle).and_then(|device| device.integrated) {
        Some(true) => 2,
        Some(false) => 1,
        None => 0,
    }
}
