//! The speech runtime's builds (S-23.4): whisper.cpp release b4938, from
//! the builds on the Runvil project's own release page (REQUIREMENTS.md
//! R-53), one zip per system, only 64-bit. Each zip's SHA-256 is the one
//! GitHub publishes for it (R-52), written here (PLAN-32.md, D10).

/// The whisper.cpp release.
pub(crate) const RELEASE: &str = "b4938";

/// One build of the speech runtime.
#[derive(Debug)]
pub(crate) struct Build {
    /// `<build>` in its address, such as `windows-x86_64`.
    pub(crate) name: &'static str,
    /// The zip's SHA-256 pin.
    pub(crate) sha256: &'static str,
    /// The library file in the zip that the Gateway opens.
    pub(crate) library: &'static str,
}

impl Build {
    /// Where the zip is fetched from (S-23.4).
    pub(crate) fn address(&self) -> String {
        format!(
            "https://github.com/cppalliance/runvil-gateway/releases/download/whisper-lib-{RELEASE}/whisper-{RELEASE}-{}.zip",
            self.name
        )
    }
}

/// Windows x86-64, on the processor.
pub(crate) const WINDOWS: Build = Build {
    name: "windows-x86_64",
    sha256: "7d4b402495dd8ce1574abcdde3fb37823155571efc3f056caaf3c2b4220de42f",
    library: "whisper.dll",
};

/// Windows x86-64, on an NVIDIA card.
pub(crate) const WINDOWS_CUDA: Build = Build {
    name: "windows-x86_64-cuda",
    sha256: "b2683fe38fd28d80fdb42d123c3e03d480786095b4a0affa0542ae1ce88ac752",
    library: "whisper.dll",
};

/// macOS on Apple processors.
pub(crate) const MACOS_ARM: Build = Build {
    name: "macos-aarch64-metal",
    sha256: "3afe9e7b5754af9bb0231e6b817f2a3dc164e8d72f7e5dab11aaab529cd0e37f",
    library: "libwhisper.dylib",
};

/// macOS on Intel processors.
pub(crate) const MACOS_X86: Build = Build {
    name: "macos-x86_64",
    sha256: "7dc019031785d1d9d5da3e0235cfd4e161b9b28dee842ef743d9a11965af081a",
    library: "libwhisper.dylib",
};

/// Linux x86-64, on the processor.
pub(crate) const LINUX: Build = Build {
    name: "linux-x86_64",
    sha256: "1f29906b27587b5ed3412bdcaaa335cd2058e2291c496a73c03a8977e387d427",
    library: "libwhisper.so",
};

/// Linux x86-64, on an NVIDIA card.
pub(crate) const LINUX_CUDA: Build = Build {
    name: "linux-x86_64-cuda",
    sha256: "d08cfcdfc72ee373745b19a71da8fd67d32fa42ac8d63cfb4a28034937eafa97",
    library: "libwhisper.so",
};

/// Linux on ARM processors.
pub(crate) const LINUX_ARM: Build = Build {
    name: "linux-aarch64",
    sha256: "30033c694a77dc5a82a73a99f846461af38820efc558fd0e2c0665c43fbeee1f",
    library: "libwhisper.so",
};

#[cfg(test)]
#[path = "builds-tests.rs"]
mod tests;
