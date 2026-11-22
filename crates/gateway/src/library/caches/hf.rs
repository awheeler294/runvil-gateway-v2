//! The Hugging Face places of the cache sizes (S-2.17, S-19.33, S-19.35):
//! the cache's home and Xet folder, the known Hugging Face homes, the
//! protected places, and the four Hugging Face rows. Split from `rows.rs`
//! to keep each file under 500 lines.

use std::path::{Path, PathBuf};

use super::rows::{Env, Owner, Row, once};

/// The Hugging Face cache's home: the folder above it when its own folder
/// is named `hub` (any letter case), else the cache itself (S-2.17).
fn home_of(cache: &Path) -> PathBuf {
    let hub = cache
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("hub"));
    match cache.parent() {
        Some(parent) if hub => parent.to_path_buf(),
        _ => cache.to_path_buf(),
    }
}

/// The Hugging Face places of S-2.17 and S-19.35.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hf {
    /// The Xet folder (`xet_dir`).
    pub(crate) xet: PathBuf,
    /// The known Hugging Face homes, each once: the cache's home, each
    /// earlier location's home, `<home>/.cache/huggingface`.
    pub(crate) known: Vec<PathBuf>,
}

impl Env<'_> {
    /// The Hugging Face places (S-2.17, S-19.35).
    pub(crate) fn hf(&self) -> Hf {
        let by_hub = !self.hf_setting && self.set("HF_HUB_CACHE").is_some();
        let hf_home = self.set("HF_HOME");
        let by_home = !self.hf_setting && !by_hub && hf_home.is_some();
        let home_dir = match &hf_home {
            Some(hf_home) if by_home => hf_home.clone(),
            _ => home_of(self.hf_cache),
        };
        let xet = self.set("HF_XET_CACHE").unwrap_or_else(|| {
            if by_hub {
                hf_home
                    .clone()
                    .unwrap_or_else(|| self.home.join(".cache").join("huggingface"))
                    .join("xet")
            } else {
                home_dir.join("xet")
            }
        });
        let mut known = vec![home_dir];
        known.extend(self.earlier.iter().map(|earlier| home_of(earlier)));
        known.push(self.home.join(".cache").join("huggingface"));
        Hf {
            xet,
            known: once(known),
        }
    }

    /// The protected places of S-19.35: the home folder, `<home>/.runvil`,
    /// the program's folders, every known Hugging Face home and its
    /// `token`, `HF_HOME` and its `token`, and `HF_TOKEN_PATH`.
    pub(crate) fn protected(&self) -> Vec<PathBuf> {
        let mut places = vec![self.home.to_path_buf(), self.home.join(".runvil")];
        places.extend(self.own.all());
        for home in self.hf().known {
            let token = home.join("token");
            places.push(home);
            places.push(token);
        }
        if let Some(hf_home) = self.set("HF_HOME") {
            places.push(hf_home.join("token"));
            places.insert(2, hf_home);
        }
        places.extend(self.set("HF_TOKEN_PATH"));
        once(places)
    }

    /// The places the program's own rows are checked against: the home
    /// folder and the known Hugging Face homes (S-19.35).
    pub(crate) fn protected_for_own(&self) -> Vec<PathBuf> {
        let mut places = vec![self.home.to_path_buf()];
        places.extend(self.hf().known);
        once(places)
    }
}

/// The four Hugging Face rows, each with the same folder in every known
/// home (S-19.33, S-19.35).
pub(super) fn hf_rows(env: &Env<'_>) -> Vec<Row> {
    let hf = env.hf();
    let row = |key, opt_in, folder: PathBuf, name: &str, extra: Vec<PathBuf>| {
        let mut also = extra;
        also.extend(hf.known.iter().map(|home| home.join(name)));
        Row {
            key,
            group: "models",
            opt_in,
            folders: vec![folder],
            also,
            owner: Owner::HuggingFace,
            patterns: false,
        }
    };
    let base = env.hf_base();
    vec![
        row("hf_xet", false, hf.xet.clone(), "xet", Vec::new()),
        row(
            "hf_assets",
            false,
            env.or("HF_ASSETS_CACHE", || base.join("assets")),
            "assets",
            Vec::new(),
        ),
        row(
            "hf_datasets",
            true,
            env.or("HF_DATASETS_CACHE", || base.join("datasets")),
            "datasets",
            Vec::new(),
        ),
        row(
            "hf_hub",
            true,
            env.hf_cache.to_path_buf(),
            "hub",
            env.earlier.to_vec(),
        ),
    ]
}
