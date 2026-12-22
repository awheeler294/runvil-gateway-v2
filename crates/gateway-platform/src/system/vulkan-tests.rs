use super::{DEVICE_PREFIX, Device, device_line, parse, to_cards};

#[test]
fn s12_5_s12_8_the_device_lines_are_cards_and_other_text_is_ignored() {
    let read = Device {
        index: 2,
        integrated: Some(true),
        free: 300,
        total: 200,
        name: "Radeon 780M".to_owned(),
    };
    let output = format!(
        "ggml_vulkan: starting\n{}0\t---\t1\n{}\n{}not a line\nnot prefixed\t1\t2\t3\t4\n{}3\t0\t10\t20\tArc(TM) A770\n",
        DEVICE_PREFIX,
        device_line(&read),
        DEVICE_PREFIX,
        DEVICE_PREFIX
    );
    let devices = parse(&output);
    assert_eq!(devices.len(), 2);
    assert_eq!(devices[0].index, 2);
    assert_eq!(devices[0].free, 200, "free memory is capped at the total");
    assert_eq!(devices[0].integrated, Some(true));
    let cards = to_cards(&devices);
    assert_eq!(cards[0].device, "Vulkan2");
    assert_eq!(cards[0].backend, "vulkan");
    assert_eq!(cards[0].vendor, "amd");
    assert_eq!(cards[0].name, "Radeon 780M");
    assert_eq!(cards[0].integrated, Some(true));
    assert_eq!(cards[1].integrated, Some(false));
    assert_eq!(cards[1].vendor, "intel");
}

#[test]
fn s12_5_an_unknown_integrated_type_stays_unknown() {
    let devices = parse(&format!("{DEVICE_PREFIX}4\t-\t0\t0\tSome card\n"));
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].integrated, None);
}

#[test]
fn s12_45_a_built_in_chip_of_any_maker_is_integrated_when_the_reading_says_so() {
    let devices = vec![
        Device {
            index: 0,
            integrated: Some(true),
            free: 1,
            total: 2,
            name: "AMD Radeon 780M".to_owned(),
        },
        Device {
            index: 1,
            integrated: Some(false),
            free: 1,
            total: 2,
            name: "NVIDIA GeForce RTX 4090".to_owned(),
        },
    ];
    let cards = to_cards(&devices);
    assert_eq!(cards[0].integrated, Some(true));
    assert_eq!(cards[1].integrated, Some(false));
}

#[cfg(unix)]
fn exited(code: u8) -> std::process::ExitStatus {
    use std::os::unix::process::ExitStatusExt as _;
    std::process::ExitStatus::from_raw(i32::from(code) << 8)
}

#[cfg(unix)]
fn crashed() -> std::process::ExitStatus {
    use std::os::unix::process::ExitStatusExt as _;
    std::process::ExitStatus::from_raw(6)
}

#[cfg(windows)]
fn exited(code: u32) -> std::process::ExitStatus {
    use std::os::windows::process::ExitStatusExt as _;
    std::process::ExitStatus::from_raw(code)
}

#[cfg(windows)]
fn crashed() -> std::process::ExitStatus {
    exited(0xC000_0005)
}

#[test]
fn s12_5_s13_37_probe_statuses_map_to_the_reading_and_its_note() {
    use super::VulkanReading;
    use super::interpret;
    use std::time::Duration;
    let line = format!("{DEVICE_PREFIX}0\t1\t2\t3\tAMD Radeon\n");
    let read = interpret(Ok((exited(0), line)));
    assert_eq!(read.reading, VulkanReading::Devices);
    assert_eq!(read.devices.len(), 1);
    assert_eq!(read.note, None);
    let none = interpret(Ok((exited(0), "nothing here".to_owned())));
    assert_eq!(none.reading, VulkanReading::NoDevice);
    assert!(none.devices.is_empty());
    assert_eq!(none.note, None);
    let failed = interpret(Ok((exited(1), "no Vulkan library".to_owned())));
    assert_eq!(failed.reading, VulkanReading::Error);
    assert_eq!(
        failed.note.as_deref(),
        Some("the Vulkan probe failed (exit code 1): no Vulkan library")
    );
    let crash = interpret(Ok((crashed(), String::new())));
    assert_eq!(crash.reading, VulkanReading::Crashed);
    assert!(crash.note.is_some());
    let timeout = interpret(Err(crate::error::PlatformError::ProcessTimedOut {
        limit: Duration::from_secs(15),
        output: String::new(),
    }));
    assert_eq!(timeout.reading, VulkanReading::Timeout);
    assert!(
        timeout
            .note
            .as_deref()
            .is_some_and(|note| note.contains("no answer within 15")),
        "{:?}",
        timeout.note
    );
    let broken = interpret(Err(crate::error::PlatformError::Io(std::io::Error::other(
        "cannot spawn",
    ))));
    assert_eq!(broken.reading, VulkanReading::Error);
    assert!(broken.note.is_some());
}

#[test]
fn s12_5_s13_37_a_crash_status_is_a_fault_and_an_error_exit_is_not() {
    assert!(!super::is_crash(exited(0)));
    assert!(!super::is_crash(exited(2)));
    assert!(super::is_crash(crashed()));
}

#[test]
fn s12_5_device_text_with_line_breaks_tabs_or_carriage_returns_stays_one_line() {
    let read = Device {
        index: 0,
        integrated: Some(true),
        free: 1,
        total: 2,
        name: "Radeon\n780M\r\tPro".to_owned(),
    };
    let line = device_line(&read);
    assert!(!line.contains(['\n', '\r']), "{line:?}");
    assert_eq!(line.matches('\t').count(), 5, "{line:?}");
    let devices = parse(&format!("{line}\n"));
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Radeon 780M Pro");
    // A line already carrying tabs and CR in its description still parses.
    let devices = parse(&format!("{DEVICE_PREFIX}1\t0\t3\t4\tArc\tA770\r\n"));
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Arc A770");
}

#[test]
fn s12_5_the_probe_program_is_the_gateway_executable() {
    assert_eq!(
        super::probe_program(),
        std::env::current_exe().map_err(|error| error.to_string())
    );
}

#[test]
fn s12_5_read_of_a_missing_probe_program_is_an_error_with_its_reason() {
    let scratch = crate::scratch::Scratch::new("vulkan-missing-probe");
    let read = super::read(&scratch.join("missing-probe"), scratch.path());
    assert_eq!(read.reading, super::VulkanReading::Error);
    assert!(read.devices.is_empty());
    assert!(
        read.note
            .as_deref()
            .is_some_and(|note| note.starts_with("the Vulkan probe failed (")),
        "{:?}",
        read.note
    );
}
