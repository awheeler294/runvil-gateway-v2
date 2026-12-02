//! `cargo xtask share-kit` (milestone 22.3): makes the zip the owner sends,
//! `target\share\Runvil-Gateway-Share-Kit.zip`, with its `.sha256` beside
//! it. The release Gateway is built and checked for the new Gateway's mark
//! by [`release_gateway`]; the zip holds the Gateway, the
//! kit's own files (`crates/xtask/share-kit/`) and the Gateway's checksum.

use std::io::{Cursor, Write as _};
use std::path::Path;

use ::swap_installer::payload;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::swap_installer::{Made, hex, release_gateway, write_pair};

/// The zip's name.
const ZIP: &str = "Runvil-Gateway-Share-Kit.zip";
/// The Gateway's name inside the zip.
const GATEWAY: &str = "runvil-gateway.exe";
/// The kit's own files, taken from `share-kit/`.
const KIT_FILES: [&str; 3] = [
    "SWAP-IN-NEW-GATEWAY.cmd",
    "SWITCH-BACK-GATEWAY.cmd",
    "READ-ME-FIRST.txt",
];

/// Makes the zip (and the line for its `.sha256` file) from the Gateway's
/// bytes and the kit's files in `kit`.
///
/// # Errors
///
/// A plain sentence when a kit file cannot be read or the zip cannot be
/// written.
pub(crate) fn make_zip(gateway: &[u8], kit: &Path) -> Result<Made, String> {
    let sums = format!("{}  {GATEWAY}\n", hex(&payload::sha256(gateway)));
    let mut files = Vec::new();
    for name in KIT_FILES {
        let path = kit.join(name);
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        files.push((name, bytes));
    }
    files.push(("SHA256SUMS.txt", sums.into_bytes()));
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let all = std::iter::once((GATEWAY, gateway))
        .chain(files.iter().map(|(name, bytes)| (*name, bytes.as_slice())));
    for (name, bytes) in all {
        let written = zip
            .start_file(name, SimpleFileOptions::default())
            .map_err(|error| error.to_string())
            .and_then(|()| zip.write_all(bytes).map_err(|error| error.to_string()));
        written.map_err(|error| format!("cannot add {name} to the zip: {error}"))?;
    }
    let file = zip
        .finish()
        .map_err(|error| format!("cannot finish the zip: {error}"))?
        .into_inner();
    let sha256_line = format!("{}  {ZIP}\n", hex(&payload::sha256(&file)));
    Ok(Made { file, sha256_line })
}

/// Builds the release Gateway and writes the zip and its checksum.
///
/// # Errors
///
/// A plain sentence when the build or a file step fails.
pub(crate) fn run(root: &Path) -> Result<String, String> {
    let (target, gateway) = release_gateway(root)?;
    let kit = root.join("crates/xtask/share-kit");
    let made = make_zip(&gateway, &kit)?;
    let zip = write_pair(&target.join("share"), ZIP, &made)?;
    Ok(format!(
        "made {} ({} bytes)\n{}",
        zip.display(),
        made.file.len(),
        made.sha256_line.trim_end()
    ))
}

#[cfg(test)]
#[path = "share_kit-tests.rs"]
mod tests;
