//! Tests of the fake Hugging Face's release files: a repo's
//! `releases/download/<tag>/<name>`, which also stands in for the speech
//! runtime's release page through the Gateway's link stand-in (S-23.4).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use gateway_fakes::hf::{self, HfConfig};
    use gateway_fakes::{FakeServer, TestDir};

    const REPO: &str = "cppalliance/runvil-gateway";
    const FILE: &str = "releases/download/whisper-lib-b4938/whisper-b4938-windows-x86_64.zip";

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    #[tokio::test]
    async fn serves_a_release_file_with_ranges() {
        let dir = TestDir::new("hf-release").unwrap();
        let root = dir.path();
        hf::add_file(root, REPO, FILE, b"the runtime zip").unwrap();
        hf::write_config(root, &HfConfig::default()).unwrap();
        let server = FakeServer::start(Path::new(env!("CARGO_BIN_EXE_fake-hf")), root).unwrap();
        let url = format!("{}/{REPO}/{FILE}", server.url());
        let whole = client().get(&url).send().await.unwrap();
        assert_eq!(whole.status().as_u16(), 200);
        assert_eq!(whole.bytes().await.unwrap().as_ref(), b"the runtime zip");
        let part = client()
            .get(&url)
            .header("range", "bytes=4-")
            .send()
            .await
            .unwrap();
        assert_eq!(part.status().as_u16(), 206);
        assert_eq!(part.bytes().await.unwrap().as_ref(), b"runtime zip");
        let missing = format!(
            "{}/{REPO}/releases/download/whisper-lib-b4938/none.zip",
            server.url()
        );
        assert_eq!(
            client()
                .get(&missing)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16(),
            404
        );
        server.stop().unwrap();
        dir.remove().unwrap();
    }
}
