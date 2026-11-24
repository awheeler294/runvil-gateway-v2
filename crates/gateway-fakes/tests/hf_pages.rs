//! Tests of the fake Hugging Face's search, model pages and publishers'
//! pictures.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use gateway_fakes::hf::{self, FileOptions, HfConfig, ModelDetails};
    use gateway_fakes::{FakeServer, TestDir, sha256_hex};
    use serde_json::{Value, json};

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    /// Three repos: two with GGUF files, one gated, and one without.
    fn serving(test: &str) -> (TestDir, FakeServer) {
        let dir = TestDir::new(test).unwrap();
        let root = dir.path();
        hf::add_file(root, "Qwen/Qwen3-4B-GGUF", "Qwen3-4B-Q4_K_M.gguf", b"four").unwrap();
        hf::add_file(root, "Qwen/Qwen3-4B-GGUF", "README.md", b"# Qwen").unwrap();
        hf::add_file(root, "acme/Qwen3-Big-GGUF", "Big-Q8_0.gguf", b"eight").unwrap();
        hf::add_file(root, "acme/qwen3-safetensors", "model.safetensors", b"st").unwrap();
        let mut config = HfConfig::default();
        config.models.insert(
            "Qwen/Qwen3-4B-GGUF".to_owned(),
            ModelDetails {
                downloads: 10,
                likes: 3,
                trending_score: 5,
                pipeline_tag: Some("text-generation".to_owned()),
                ..ModelDetails::default()
            },
        );
        config.models.insert(
            "acme/Qwen3-Big-GGUF".to_owned(),
            ModelDetails {
                downloads: 20,
                trending_score: 1,
                private: true,
                ..ModelDetails::default()
            },
        );
        config
            .gated
            .insert("acme/Qwen3-Big-GGUF".to_owned(), "t".to_owned());
        config.files.insert(
            "Qwen/Qwen3-4B-GGUF/README.md".to_owned(),
            FileOptions {
                no_lfs: true,
                ..FileOptions::default()
            },
        );
        hf::write_config(root, &config).unwrap();
        let server = FakeServer::start(Path::new(env!("CARGO_BIN_EXE_fake-hf")), root).unwrap();
        (dir, server)
    }

    async fn get(url: &str) -> (u16, Value) {
        let response = client().get(url).send().await.unwrap();
        let status = response.status().as_u16();
        (
            status,
            serde_json::from_str(&response.text().await.unwrap()).unwrap_or(Value::Null),
        )
    }

    fn ids(results: &Value) -> Vec<&str> {
        results
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["id"].as_str().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn search_filters_sorts_and_cuts() {
        let (dir, server) = serving("hf-search");
        let base = format!("{}/api/models", server.url());
        let (status, all) = get(&format!("{base}?search=QWEN3")).await;
        assert_eq!(status, 200);
        assert_eq!(
            ids(&all),
            [
                "Qwen/Qwen3-4B-GGUF",
                "acme/Qwen3-Big-GGUF",
                "acme/qwen3-safetensors"
            ]
        );
        assert!(all[0].get("siblings").is_none());
        let first = &all[0];
        assert_eq!(first["downloads"], json!(10));
        assert_eq!(first["pipeline_tag"], json!("text-generation"));
        assert_eq!(first["gated"], json!(false));
        assert_eq!(first["tags"], json!(["gguf"]));
        assert_eq!(all[1]["gated"], json!("manual"));
        assert_eq!(all[1]["private"], json!(true));

        let (_, gguf) = get(&format!(
            "{base}?search=qwen&filter=gguf&sort=downloads&direction=-1&full=true"
        ))
        .await;
        assert_eq!(ids(&gguf), ["acme/Qwen3-Big-GGUF", "Qwen/Qwen3-4B-GGUF"]);
        assert_eq!(gguf[0]["siblings"], json!([{"rfilename": "Big-Q8_0.gguf"}]));

        let (_, trending) = get(&format!("{base}?filter=gguf&sort=trendingScore&limit=1")).await;
        assert_eq!(ids(&trending), ["Qwen/Qwen3-4B-GGUF"]);
        let (_, tagged) = get(&format!("{base}?pipeline_tag=text-generation")).await;
        assert_eq!(ids(&tagged), ["Qwen/Qwen3-4B-GGUF"]);
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    #[tokio::test]
    async fn model_pages_list_files_with_sizes_when_asked() {
        let (dir, server) = serving("hf-model-page");
        let base = format!("{}/api/models", server.url());
        let (status, page) = get(&format!("{base}/Qwen/Qwen3-4B-GGUF?blobs=true")).await;
        assert_eq!(status, 200);
        assert_eq!(page["id"], json!("Qwen/Qwen3-4B-GGUF"));
        assert_eq!(page["author"], json!("Qwen"));
        assert_eq!(page["usedStorage"], json!(10));
        let siblings = page["siblings"].as_array().unwrap();
        assert_eq!(siblings[0]["rfilename"], json!("Qwen3-4B-Q4_K_M.gguf"));
        assert_eq!(siblings[0]["size"], json!(4));
        assert_eq!(siblings[0]["lfs"]["sha256"], json!(sha256_hex(b"four")));
        assert_eq!(siblings[1]["rfilename"], json!("README.md"));
        assert!(siblings[1].get("lfs").is_none());

        let (_, plain) = get(&format!("{base}/Qwen/Qwen3-4B-GGUF")).await;
        assert!(plain["siblings"][0].get("size").is_none());
        // A gated repo's page is public.
        let (status, gated) = get(&format!("{base}/acme/Qwen3-Big-GGUF")).await;
        assert_eq!(status, 200);
        assert_eq!(gated["gated"], json!("manual"));
        let (status, _) = get(&format!("{base}/nobody/nothing")).await;
        assert_eq!(status, 401);
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    #[tokio::test]
    async fn publishers_pictures_are_not_found() {
        let (dir, server) = serving("hf-avatars");
        let response = client()
            .get(format!("{}/api/avatars/Qwen", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 404);
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    #[tokio::test]
    async fn a_refused_token_is_answered_401_everywhere_on_hugging_face() {
        let dir = TestDir::new("hf-refused-token").unwrap();
        let root = dir.path();
        hf::add_file(root, "Qwen/Qwen3-4B-GGUF", "Qwen3-4B-Q4_K_M.gguf", b"four").unwrap();
        let config = HfConfig {
            refused_tokens: vec!["expired".to_owned()],
            ..HfConfig::default()
        };
        hf::write_config(root, &config).unwrap();
        let server = FakeServer::start(Path::new(env!("CARGO_BIN_EXE_fake-hf")), root).unwrap();
        let base = server.url();
        let tree = format!("{base}/api/models/Qwen/Qwen3-4B-GGUF/tree/main?recursive=true");
        let file = format!("{base}/Qwen/Qwen3-4B-GGUF/resolve/main/Qwen3-4B-Q4_K_M.gguf");
        for url in [&tree, &file] {
            let refused = client()
                .get(url)
                .bearer_auth("expired")
                .send()
                .await
                .unwrap();
            assert_eq!(refused.status().as_u16(), 401, "{url}");
            assert_eq!(
                refused.headers()["x-error-message"],
                "Invalid credentials in Authorization header"
            );
            let anonymous = client().get(url).send().await.unwrap();
            assert_eq!(anonymous.status().as_u16(), 200, "{url}");
            let other = client().get(url).bearer_auth("fine").send().await.unwrap();
            assert_eq!(other.status().as_u16(), 200, "{url}");
        }
        server.stop().unwrap();
        dir.remove().unwrap();
    }
}
