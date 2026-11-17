//! Tests of the fake Hugging Face: file lists, downloads with ranges, drops,
//! wrong checksums, refusals, chosen statuses and slow transfers.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use gateway_fakes::hf::{self, FileOptions, HfConfig};
    use gateway_fakes::rule::Rule;
    use gateway_fakes::{FakeServer, TestDir, record, sha256_hex};
    use serde_json::Value;

    const REPO: &str = "ggml-org/Tiny-GGUF";

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    /// Bytes that differ at every position, so a wrong offset shows.
    fn content(len: usize) -> Vec<u8> {
        (0..len)
            .map(|index| u8::try_from(index % 251).unwrap())
            .collect()
    }

    /// A test folder with a repo of three files, and the fake serving it.
    fn serving(test: &str, config: &HfConfig) -> (TestDir, FakeServer) {
        let dir = TestDir::new(test).unwrap();
        let root = dir.path();
        hf::add_file(root, REPO, "Tiny-Q4_K_M.gguf", &content(5000)).unwrap();
        hf::add_file(root, REPO, "README.md", b"# Tiny").unwrap();
        hf::add_file(root, REPO, "mmproj/mmproj-F16.gguf", &content(300)).unwrap();
        hf::write_config(root, config).unwrap();
        let server = FakeServer::start(Path::new(env!("CARGO_BIN_EXE_fake-hf")), root).unwrap();
        (dir, server)
    }

    fn finish(dir: TestDir, server: FakeServer) {
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    async fn get(url: &str) -> reqwest::Response {
        client().get(url).send().await.unwrap()
    }

    async fn json_of(response: reqwest::Response) -> Value {
        serde_json::from_str(&response.text().await.unwrap()).unwrap()
    }

    fn header<'a>(response: &'a reqwest::Response, name: &str) -> Option<&'a str> {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
    }

    #[tokio::test]
    async fn lists_files_with_sizes_and_checksums() {
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/README.md"),
            FileOptions {
                no_lfs: true,
                ..FileOptions::default()
            },
        );
        let (dir, server) = serving("hf-list", &config);
        let url = format!(
            "{}/api/models/{REPO}/tree/main?recursive=true",
            server.url()
        );
        let list = json_of(get(&url).await).await;
        let paths: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["path"].as_str().unwrap())
            .collect();
        assert_eq!(
            paths,
            vec![
                "README.md",
                "Tiny-Q4_K_M.gguf",
                "mmproj",
                "mmproj/mmproj-F16.gguf"
            ]
        );
        let model = &list[1];
        assert_eq!(model["type"], "file");
        assert_eq!(model["size"], 5000);
        assert_eq!(model["lfs"]["size"], 5000);
        assert_eq!(model["lfs"]["oid"], sha256_hex(&content(5000)));
        assert_eq!(list[0]["size"], 6);
        assert!(list[0].get("lfs").is_none());
        assert_eq!(list[2]["type"], "directory");

        let top =
            json_of(get(&format!("{}/api/models/{REPO}/tree/main", server.url())).await).await;
        assert_eq!(top.as_array().unwrap().len(), 3);
        let escaped = format!("{}/api/models/ggml-org/Tiny%2DGGUF/tree/main", server.url());
        assert_eq!(get(&escaped).await.status().as_u16(), 200);
        finish(dir, server);
    }

    #[tokio::test]
    async fn pages_the_file_list() {
        let config = HfConfig {
            page_size: Some(1),
            ..HfConfig::default()
        };
        let (dir, server) = serving("hf-pages", &config);
        let mut next = Some(format!(
            "{}/api/models/{REPO}/tree/main?recursive=true",
            server.url()
        ));
        let mut paths = Vec::new();
        while let Some(url) = next.take() {
            let response = get(&url).await;
            next = header(&response, "link").map(|link| {
                assert!(link.ends_with("; rel=\"next\""), "{link}");
                link[1..link.find('>').unwrap()].to_owned()
            });
            for entry in json_of(response).await.as_array().unwrap() {
                paths.push(entry["path"].as_str().unwrap().to_owned());
            }
            assert!(paths.len() <= 4, "the pages do not end");
        }
        assert_eq!(paths.len(), 4);
        finish(dir, server);
    }

    #[tokio::test]
    async fn downloads_whole_files_ranges_and_heads() {
        let (dir, server) = serving("hf-download", &HfConfig::default());
        let url = format!("{}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf", server.url());
        let whole = client()
            .get(&url)
            .header("user-agent", "runvil-gateway/0.4.0-dev")
            .send()
            .await
            .unwrap();
        assert_eq!(whole.status().as_u16(), 200);
        let sha = sha256_hex(&content(5000));
        assert_eq!(header(&whole, "accept-ranges"), Some("bytes"));
        assert_eq!(header(&whole, "content-length"), Some("5000"));
        assert_eq!(header(&whole, "etag"), Some(format!("\"{sha}\"").as_str()));
        assert_eq!(header(&whole, "x-linked-size"), Some("5000"));
        assert_eq!(header(&whole, "x-repo-commit"), Some(hf::COMMIT));
        assert_eq!(whole.bytes().await.unwrap().as_ref(), content(5000));

        let part = client()
            .get(&url)
            .header("range", "bytes=4000-")
            .send()
            .await
            .unwrap();
        assert_eq!(part.status().as_u16(), 206);
        assert_eq!(header(&part, "content-range"), Some("bytes 4000-4999/5000"));
        assert_eq!(part.bytes().await.unwrap().as_ref(), &content(5000)[4000..]);

        let beyond_end = client()
            .get(&url)
            .header("range", "bytes=5000-")
            .send()
            .await
            .unwrap();
        assert_eq!(beyond_end.status().as_u16(), 416);

        let head = client().head(&url).send().await.unwrap();
        assert_eq!(head.status().as_u16(), 200);
        assert_eq!(header(&head, "content-length"), Some("5000"));
        assert!(header(&head, "x-xet-hash").is_none());
        assert!(head.bytes().await.unwrap().is_empty());

        let nested = format!(
            "{}/{REPO}/resolve/main/mmproj/mmproj-F16.gguf",
            server.url()
        );
        assert_eq!(get(&nested).await.bytes().await.unwrap().len(), 300);

        let recorded = record::requests(dir.path()).unwrap();
        assert_eq!(
            recorded[0].header("user-agent"),
            Some("runvil-gateway/0.4.0-dev")
        );
        assert_eq!(recorded[1].header("range"), Some("bytes=4000-"));
        assert_eq!(recorded[3].method, "HEAD");
        finish(dir, server);
    }

    #[tokio::test]
    async fn drops_a_download_part_way_so_it_can_resume() {
        let mut config = HfConfig::default();
        config.files.insert(
            format!("{REPO}/Tiny-Q4_K_M.gguf"),
            FileOptions {
                drop_after: Some(1200),
                drop_times: Some(1),
                ..FileOptions::default()
            },
        );
        let (dir, server) = serving("hf-drop", &config);
        let url = format!("{}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf", server.url());
        let mut first = get(&url).await;
        assert_eq!(header(&first, "content-length"), Some("5000"));
        let mut part = Vec::new();
        let broke = loop {
            match first.chunk().await {
                Ok(Some(chunk)) => part.extend_from_slice(&chunk),
                Ok(None) => break false,
                Err(_) => break true,
            }
        };
        assert!(broke, "the connection was not broken");
        assert_eq!(part.len(), 1200);
        let rest = client()
            .get(&url)
            .header("range", format!("bytes={}-", part.len()))
            .send()
            .await
            .unwrap();
        assert_eq!(rest.status().as_u16(), 206);
        part.extend_from_slice(&rest.bytes().await.unwrap());
        assert_eq!(sha256_hex(&part), sha256_hex(&content(5000)));
        finish(dir, server);
    }

    #[tokio::test]
    async fn lists_a_wrong_checksum_and_ignores_a_range_when_told() {
        let mut config = HfConfig::default();
        let wrong = "0".repeat(64);
        config.files.insert(
            format!("{REPO}/Tiny-Q4_K_M.gguf"),
            FileOptions {
                sha256: Some(wrong.clone()),
                ignore_range: true,
                ..FileOptions::default()
            },
        );
        let (dir, server) = serving("hf-wrong", &config);
        let list =
            json_of(get(&format!("{}/api/models/{REPO}/tree/main", server.url())).await).await;
        assert_eq!(list[1]["lfs"]["oid"], wrong.as_str());
        let url = format!("{}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf", server.url());
        let whole = client()
            .get(&url)
            .header("range", "bytes=100-")
            .send()
            .await
            .unwrap();
        assert_eq!(whole.status().as_u16(), 200);
        assert_eq!(whole.bytes().await.unwrap().len(), 5000);
        finish(dir, server);
    }

    #[tokio::test]
    async fn refuses_missing_repos_files_revisions_and_gated_repos() {
        let mut config = HfConfig::default();
        config.gated.insert(REPO.to_owned(), "hf_right".to_owned());
        let (dir, server) = serving("hf-refusals", &config);
        let base = server.url();
        let missing_repo = get(&format!("{base}/api/models/nobody/none/tree/main")).await;
        assert_eq!(missing_repo.status().as_u16(), 401);
        assert_eq!(header(&missing_repo, "x-error-code"), Some("RepoNotFound"));
        assert_eq!(
            header(&missing_repo, "x-error-message"),
            Some("Repository not found")
        );

        let url = format!("{base}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf");
        let anonymous = get(&url).await;
        assert_eq!(anonymous.status().as_u16(), 401);
        assert_eq!(header(&anonymous, "x-error-code"), Some("GatedRepo"));
        let wrong = client()
            .get(&url)
            .bearer_auth("hf_wrong")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 403);
        let right = client()
            .get(&url)
            .bearer_auth("hf_right")
            .send()
            .await
            .unwrap();
        assert_eq!(right.status().as_u16(), 200);

        let missing_file = client()
            .get(format!("{base}/{REPO}/resolve/main/none.gguf"))
            .bearer_auth("hf_right")
            .send()
            .await
            .unwrap();
        assert_eq!(missing_file.status().as_u16(), 404);
        assert_eq!(header(&missing_file, "x-error-code"), Some("EntryNotFound"));
        let other_revision = client()
            .get(format!("{base}/{REPO}/resolve/dev/Tiny-Q4_K_M.gguf"))
            .bearer_auth("hf_right")
            .send()
            .await
            .unwrap();
        assert_eq!(other_revision.status().as_u16(), 404);
        assert_eq!(
            header(&other_revision, "x-error-code"),
            Some("RevisionNotFound")
        );
        std::fs::write(dir.join("repos").join("secret"), b"outside").unwrap();
        let escape = get(&format!("{base}/{REPO}/resolve/main/..%2F..%2Fsecret")).await;
        assert_eq!(escape.status().as_u16(), 400);
        finish(dir, server);
    }

    #[tokio::test]
    async fn answers_chosen_statuses_and_follows_changed_settings() {
        let (dir, server) = serving("hf-rules", &HfConfig::default());
        let url = format!("{}/{REPO}/resolve/main/README.md", server.url());
        assert_eq!(get(&url).await.status().as_u16(), 200);
        let config = HfConfig {
            rules: vec![
                Rule::new(&format!("/{REPO}/resolve"), 503, "busy")
                    .times(1)
                    .header("retry-after", "1"),
            ],
            ..HfConfig::default()
        };
        hf::write_config(dir.path(), &config).unwrap();
        let busy = get(&url).await;
        assert_eq!(busy.status().as_u16(), 503);
        assert_eq!(header(&busy, "retry-after"), Some("1"));
        assert_eq!(busy.text().await.unwrap(), "busy");
        assert_eq!(get(&url).await.status().as_u16(), 200);
        finish(dir, server);
    }

    #[tokio::test]
    async fn sends_slowly_when_told() {
        let config = HfConfig {
            bytes_per_second: Some(5000),
            ..HfConfig::default()
        };
        let (dir, server) = serving("hf-slow", &config);
        let url = format!("{}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf", server.url());
        let started = Instant::now();
        assert_eq!(get(&url).await.bytes().await.unwrap().len(), 5000);
        // 5000 bytes at 5000 a second, in tenths: at least nine pauses of 100 ms.
        assert!(started.elapsed() >= Duration::from_millis(900));
        finish(dir, server);
    }

    #[tokio::test]
    async fn stops_when_its_standard_input_closes() {
        let (dir, mut server) = serving("hf-stdin", &HfConfig::default());
        server.process().close_stdin();
        let status = server.process().wait(Duration::from_secs(30)).unwrap();
        assert!(status.success());
        finish(dir, server);
    }

    #[tokio::test]
    async fn answers_404_for_a_missing_repo_when_told() {
        let config = HfConfig {
            missing_repo_404: true,
            ..HfConfig::default()
        };
        let (dir, server) = serving("hf-missing-404", &config);
        let missing = get(&format!(
            "{}/api/models/nobody/none/tree/main",
            server.url()
        ))
        .await;
        assert_eq!(missing.status().as_u16(), 404);
        assert_eq!(header(&missing, "x-error-code"), Some("RepoNotFound"));
        finish(dir, server);
    }

    #[tokio::test]
    async fn gates_file_lists_by_token() {
        let mut config = HfConfig::default();
        config.gated.insert(REPO.to_owned(), "hf_right".to_owned());
        let (dir, server) = serving("hf-gated-list", &config);
        let url = format!(
            "{}/api/models/{REPO}/tree/main?recursive=true",
            server.url()
        );
        let anonymous = get(&url).await;
        assert_eq!(anonymous.status().as_u16(), 401);
        assert_eq!(header(&anonymous, "x-error-code"), Some("GatedRepo"));
        let wrong = client()
            .get(&url)
            .bearer_auth("hf_wrong")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 403);
        assert_eq!(header(&wrong, "x-error-code"), Some("GatedRepo"));
        let right = client()
            .get(&url)
            .bearer_auth("hf_right")
            .send()
            .await
            .unwrap();
        assert_eq!(right.status().as_u16(), 200);
        assert_eq!(json_of(right).await.as_array().unwrap().len(), 4);
        finish(dir, server);
    }

    #[tokio::test]
    async fn redirects_downloads_to_a_file_host() {
        let config = HfConfig {
            redirect_downloads: true,
            ..HfConfig::default()
        };
        let (dir, server) = serving("hf-redirect", &config);
        let no_follow = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let url = format!("{}/{REPO}/resolve/main/Tiny-Q4_K_M.gguf", server.url());
        let sha = sha256_hex(&content(5000));
        for head in [false, true] {
            let request = if head {
                no_follow.head(&url)
            } else {
                no_follow.get(&url)
            };
            let moved = request.bearer_auth("hf_token").send().await.unwrap();
            assert_eq!(moved.status().as_u16(), 302);
            assert_eq!(header(&moved, "x-linked-size"), Some("5000"));
            assert_eq!(
                header(&moved, "x-linked-etag"),
                Some(format!("\"{sha}\"").as_str())
            );
            assert!(header(&moved, "x-xet-hash").is_none());
        }
        let moved = no_follow.get(&url).send().await.unwrap();
        let location = header(&moved, "location").unwrap().to_owned();
        assert!(location.starts_with("http://127.0.0.1:"), "{location}");
        assert!(
            !location.starts_with(&format!("{}/", server.url())),
            "{location}"
        );

        let part = no_follow
            .get(&location)
            .header("range", "bytes=1000-")
            .send()
            .await
            .unwrap();
        assert_eq!(part.status().as_u16(), 206);
        assert_eq!(header(&part, "content-range"), Some("bytes 1000-4999/5000"));
        assert_eq!(part.bytes().await.unwrap().as_ref(), &content(5000)[1000..]);
        let followed = client().get(&url).send().await.unwrap();
        assert_eq!(followed.bytes().await.unwrap().as_ref(), content(5000));

        let file_port = record::requests(dir.path())
            .unwrap()
            .iter()
            .map(|request| request.port)
            .find(|port| *port != server.port());
        assert!(file_port.is_some(), "the file host recorded nothing");
        let on_main = get(&format!(
            "{}{}",
            server.url(),
            &location[location.find("/files").unwrap()..]
        ))
        .await;
        assert_eq!(on_main.status().as_u16(), 404);
        finish(dir, server);
    }
}
