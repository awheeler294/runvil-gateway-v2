//! Tests of the fake GitHub: llama.cpp's releases, their files and digests,
//! missing files, paging and chosen statuses such as rate limits.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use gateway_fakes::github::{self, Asset, GithubConfig, Release};
    use gateway_fakes::rule::Rule;
    use gateway_fakes::{FakeServer, TestDir, llama, record, sha256_hex};
    use serde_json::Value;

    const ZIP: &str = "llama-b6000-bin-win-vulkan-x64.zip";
    const RELEASES: &str = "/repos/ggml-org/llama.cpp/releases";

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn release(tag: &str, assets: Vec<Asset>) -> Release {
        Release {
            tag_name: tag.to_owned(),
            assets,
            ..Release::default()
        }
    }

    /// A test folder holding `files`, and the fake serving `config` from it.
    fn serving(
        test: &str,
        files: &[(&str, &[u8])],
        config: &GithubConfig,
    ) -> (TestDir, FakeServer) {
        let dir = TestDir::new(test).unwrap();
        for (name, bytes) in files {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        github::write_config(dir.path(), config).unwrap();
        let exe = Path::new(env!("CARGO_BIN_EXE_fake-github"));
        let server = FakeServer::start(exe, dir.path()).unwrap();
        (dir, server)
    }

    fn finish(dir: TestDir, server: FakeServer) {
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    async fn get_json(url: &str) -> (u16, Option<String>, Value) {
        let response = client()
            .get(url)
            .header("accept", "application/vnd.github+json")
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        let link = response
            .headers()
            .get("link")
            .map(|link| link.to_str().unwrap().to_owned());
        let body = serde_json::from_str(&response.text().await.unwrap()).unwrap();
        (status, link, body)
    }

    #[tokio::test]
    async fn lists_releases_shaped_like_llama_cpps() {
        let config = GithubConfig {
            releases: vec![
                release("b6001", vec![]),
                release("b6000", vec![Asset::new(ZIP, "build.zip")]),
            ],
            ..GithubConfig::default()
        };
        let (dir, server) = serving("gh-list", &[("build.zip", b"zip bytes")], &config);
        let (status, link, list) = get_json(&format!("{}{RELEASES}", server.url())).await;
        assert_eq!(status, 200);
        assert!(link.is_none());
        assert_eq!(list[0]["tag_name"], "b6001");
        assert_eq!(list[0]["prerelease"], true);
        assert_eq!(list[0]["draft"], false);
        let asset = &list[1]["assets"][0];
        assert_eq!(asset["name"], ZIP);
        assert_eq!(asset["size"], 9);
        assert_eq!(
            asset["digest"],
            format!("sha256:{}", sha256_hex(b"zip bytes")).as_str()
        );
        let download = asset["browser_download_url"].as_str().unwrap();
        assert_eq!(
            download,
            format!(
                "{}/ggml-org/llama.cpp/releases/download/b6000/{ZIP}",
                server.url()
            )
        );
        let bytes = client()
            .get(download)
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(bytes.as_ref(), b"zip bytes");
        let recorded = record::requests(dir.path()).unwrap();
        assert_eq!(
            recorded[0].header("accept"),
            Some("application/vnd.github+json")
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn finds_a_release_by_tag_only_in_llama_cpp() {
        let config = GithubConfig {
            releases: vec![release("b6000", vec![])],
            ..GithubConfig::default()
        };
        let (dir, server) = serving("gh-tag", &[], &config);
        let base = server.url();
        let (status, _, found) = get_json(&format!("{base}{RELEASES}/tags/b6000")).await;
        assert_eq!(status, 200);
        assert_eq!(found["tag_name"], "b6000");
        let (status, _, missing) = get_json(&format!("{base}{RELEASES}/tags/b1")).await;
        assert_eq!(status, 404);
        assert_eq!(missing["message"], "Not Found");
        let (status, _, _) = get_json(&format!("{base}/repos/someone/llama.cpp/releases")).await;
        assert_eq!(status, 404);
        finish(dir, server);
    }

    /// The address of the `Link` header part marked `rel="<rel>"`.
    fn link_part(link: &str, rel: &str) -> Option<String> {
        link.split(", ")
            .find(|part| part.ends_with(&format!("; rel=\"{rel}\"")))
            .map(|part| part[1..part.find('>').unwrap()].to_owned())
    }

    #[tokio::test]
    async fn pages_the_release_list() {
        let config = GithubConfig {
            releases: vec![
                release("b3", vec![]),
                release("b2", vec![]),
                release("b1", vec![]),
            ],
            ..GithubConfig::default()
        };
        let (dir, server) = serving("gh-pages", &[], &config);
        let base = format!("{}{RELEASES}", server.url());
        let (_, link, _) = get_json(&format!("{base}?per_page=1")).await;
        let link = link.unwrap();
        assert_eq!(
            link_part(&link, "next").unwrap(),
            format!("{base}?per_page=1&page=2")
        );
        assert_eq!(
            link_part(&link, "last").unwrap(),
            format!("{base}?per_page=1&page=3")
        );
        let mut next = Some(format!("{base}?per_page=2"));
        let mut tags = Vec::new();
        while let Some(url) = next.take() {
            let (_, link, page) = get_json(&url).await;
            next = link.and_then(|link| link_part(&link, "next"));
            for release in page.as_array().unwrap() {
                tags.push(release["tag_name"].as_str().unwrap().to_owned());
            }
            assert!(tags.len() <= 3, "the pages do not end");
        }
        assert_eq!(tags, vec!["b3", "b2", "b1"]);
        finish(dir, server);
    }

    #[tokio::test]
    async fn lists_digests_missing_wrong_or_given_and_missing_files() {
        let asset = |name: &str, digest: Option<&str>| Asset {
            digest: digest.map(str::to_owned),
            ..Asset::new(name, "build.zip")
        };
        let config = GithubConfig {
            releases: vec![release(
                "b6000",
                vec![
                    asset("none.zip", Some("none")),
                    asset("wrong.zip", Some("wrong")),
                    asset("given.zip", Some("sha256:abc")),
                    Asset {
                        name: "gone.zip".to_owned(),
                        size: Some(1234),
                        ..Asset::default()
                    },
                ],
            )],
            ..GithubConfig::default()
        };
        let (dir, server) = serving("gh-digests", &[("build.zip", b"zip bytes")], &config);
        let (_, _, found) = get_json(&format!("{}{RELEASES}/tags/b6000", server.url())).await;
        let assets = found["assets"].as_array().unwrap();
        assert!(assets[0]["digest"].is_null());
        let wrong = assets[1]["digest"].as_str().unwrap();
        assert!(wrong.starts_with("sha256:"));
        assert_ne!(wrong, format!("sha256:{}", sha256_hex(b"zip bytes")));
        assert_eq!(assets[2]["digest"], "sha256:abc");
        assert_eq!(assets[3]["size"], 1234);
        assert!(assets[3]["digest"].is_null());
        let gone = assets[3]["browser_download_url"].as_str().unwrap();
        assert_eq!(
            client().get(gone).send().await.unwrap().status().as_u16(),
            404
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn answers_rate_limits_and_other_chosen_statuses() {
        let config = GithubConfig {
            releases: vec![release("b6000", vec![])],
            rules: vec![
                Rule::new(RELEASES, 403, r#"{"message": "API rate limit exceeded"}"#)
                    .times(1)
                    .header("x-ratelimit-remaining", "0")
                    .header("x-ratelimit-reset", "1900000000"),
                Rule::new(RELEASES, 429, "")
                    .times(1)
                    .header("retry-after", "30"),
            ],
            ..GithubConfig::default()
        };
        let (dir, server) = serving("gh-rules", &[], &config);
        let url = format!("{}{RELEASES}", server.url());
        let limited = client().get(&url).send().await.unwrap();
        assert_eq!(limited.status().as_u16(), 403);
        assert_eq!(limited.headers()["x-ratelimit-remaining"], "0");
        assert!(limited.text().await.unwrap().contains("rate limit"));
        let too_many = client().get(&url).send().await.unwrap();
        assert_eq!(too_many.status().as_u16(), 429);
        assert_eq!(too_many.headers()["retry-after"], "30");
        assert_eq!(
            client().get(&url).send().await.unwrap().status().as_u16(),
            200
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn serves_the_fake_llama_server_in_a_build_zip() {
        let dir = TestDir::new("gh-zip-state").unwrap();
        let zip = llama::llama_zip(
            Path::new(env!("CARGO_BIN_EXE_fake-llama-server")),
            dir.path(),
        )
        .unwrap();
        let config = GithubConfig {
            releases: vec![release("b6000", vec![Asset::new(ZIP, ZIP)])],
            ..GithubConfig::default()
        };
        let (root, server) = serving("gh-zip", &[(ZIP, &zip)], &config);
        let (_, _, found) = get_json(&format!("{}{RELEASES}/tags/b6000", server.url())).await;
        let asset = &found["assets"][0];
        let fetched = client()
            .get(asset["browser_download_url"].as_str().unwrap())
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(
            asset["digest"],
            format!("sha256:{}", sha256_hex(&fetched)).as_str()
        );
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(fetched.to_vec())).unwrap();
        let program = archive.by_name(llama::program_name()).unwrap();
        assert_eq!(program.compression(), zip::CompressionMethod::Deflated);
        finish(root, server);
        dir.remove().unwrap();
    }

    #[tokio::test]
    async fn sends_a_file_slowly_when_told() {
        let slow = Asset {
            bytes_per_second: Some(100_000),
            ..Asset::new(ZIP, "build.zip")
        };
        let config = GithubConfig {
            releases: vec![release("b6000", vec![slow])],
            ..GithubConfig::default()
        };
        let bytes = vec![7u8; 50_000];
        let (dir, server) = serving("gh-slow", &[("build.zip", &bytes)], &config);
        let started = std::time::Instant::now();
        let fetched = client()
            .get(format!(
                "{}/ggml-org/llama.cpp/releases/download/b6000/{ZIP}",
                server.url()
            ))
            .send()
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(fetched.len(), bytes.len());
        assert!(
            started.elapsed() >= std::time::Duration::from_millis(300),
            "{:?}",
            started.elapsed()
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn redirects_downloads_to_an_assets_host() {
        let config = GithubConfig {
            releases: vec![release("b6000", vec![Asset::new(ZIP, "build.zip")])],
            redirect_downloads: true,
            ..GithubConfig::default()
        };
        let bytes: Vec<u8> = (0..3000u32)
            .map(|n| u8::try_from(n % 256).unwrap())
            .collect();
        let (dir, server) = serving("gh-redirect", &[("build.zip", &bytes)], &config);
        let (_, _, found) = get_json(&format!("{}{RELEASES}/tags/b6000", server.url())).await;
        let download = found["assets"][0]["browser_download_url"]
            .as_str()
            .unwrap()
            .to_owned();
        let no_follow = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let moved = no_follow.get(&download).send().await.unwrap();
        assert_eq!(moved.status().as_u16(), 302);
        let location = moved.headers()["location"].to_str().unwrap().to_owned();
        assert!(location.starts_with("http://127.0.0.1:"), "{location}");
        assert!(
            !location.starts_with(&format!("{}/", server.url())),
            "{location}"
        );
        let part = no_follow
            .get(&location)
            .header("range", "bytes=2000-")
            .send()
            .await
            .unwrap();
        assert_eq!(part.status().as_u16(), 206);
        assert_eq!(part.headers()["content-range"], "bytes 2000-2999/3000");
        assert_eq!(part.bytes().await.unwrap().as_ref(), &bytes[2000..]);
        let followed = client().get(&download).send().await.unwrap();
        assert_eq!(followed.bytes().await.unwrap().as_ref(), bytes.as_slice());
        let ports: Vec<u16> = record::requests(dir.path())
            .unwrap()
            .iter()
            .map(|request| request.port)
            .collect();
        assert!(ports.iter().any(|port| *port != server.port()), "{ports:?}");
        finish(dir, server);
    }
}
