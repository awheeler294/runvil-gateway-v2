//! Tests of the fake online provider's web search: `GET <any>/web/search`
//! answers the chosen results in `web.results`, records each request with
//! its headers and query, refuses a `count` above 20 and, like Brave, sends
//! `extra_snippets` only when asked with `extra_snippets=true`.

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use gateway_fakes::provider::{self, ProviderConfig, SearchConfig};
    use gateway_fakes::rule::Rule;
    use gateway_fakes::{FakeServer, TestDir, record};
    use serde_json::{Value, json};

    fn client() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    fn serving(test: &str, config: &ProviderConfig) -> (TestDir, FakeServer) {
        let dir = TestDir::new(test).unwrap();
        provider::write_config(dir.path(), config).unwrap();
        let exe = Path::new(env!("CARGO_BIN_EXE_fake-provider"));
        let server = FakeServer::start(exe, dir.path()).unwrap();
        (dir, server)
    }

    fn finish(dir: TestDir, server: FakeServer) {
        server.stop().unwrap();
        dir.remove().unwrap();
    }

    async fn search(url: &str) -> (u16, Value) {
        let response = client()
            .get(url)
            .header("x-subscription-token", "fake-search-key")
            .send()
            .await
            .unwrap();
        let status = response.status().as_u16();
        let body = serde_json::from_str(&response.text().await.unwrap()).unwrap_or(Value::Null);
        (status, body)
    }

    #[tokio::test]
    async fn answers_a_search_with_the_chosen_results_and_records_it() {
        let results = vec![
            json!({"url": "https://a.example/1"}),
            json!({"url": "https://b.example/2", "other": 1}),
        ];
        let config = ProviderConfig {
            search: SearchConfig {
                results: results.clone(),
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search", &config);
        let (status, body) = search(&format!(
            "{}/res/v1/web/search?q=rust+news&count=20",
            server.url()
        ))
        .await;
        assert_eq!(status, 200);
        assert_eq!(body, json!({"web": {"results": results}}));
        let recorded = record::requests(dir.path()).unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].method, "GET");
        assert_eq!(recorded[0].path(), "/res/v1/web/search");
        assert_eq!(
            recorded[0].target,
            "/res/v1/web/search?q=rust+news&count=20"
        );
        assert_eq!(
            recorded[0].header("X-Subscription-Token"),
            Some("fake-search-key")
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn sends_a_result_in_brave_s_shape_with_its_named_fields() {
        // The names on Brave's web search documentation page (16.38).
        let result = provider::brave_result(
            "https://a.example/1",
            "<b>Title</b>",
            "A &amp; B",
            &["one", "two"],
        );
        assert_eq!(
            result,
            json!({"title": "<b>Title</b>", "url": "https://a.example/1",
                   "description": "A &amp; B", "extra_snippets": ["one", "two"]})
        );
        let config = ProviderConfig {
            search: SearchConfig {
                results: vec![result.clone()],
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search-brave-shape", &config);
        let (status, body) = search(&format!(
            "{}/web/search?q=x&extra_snippets=true",
            server.url()
        ))
        .await;
        assert_eq!(status, 200);
        assert_eq!(body, json!({"web": {"results": [result]}}));
        finish(dir, server);
    }

    #[tokio::test]
    async fn sends_extra_snippets_only_when_asked_with_extra_snippets_true() {
        // As Brave does (milestone 16.38, decision 531): without
        // `extra_snippets=true` a result's `extra_snippets` is left out;
        // its other fields are sent as chosen.
        let mut result = provider::brave_result("https://a.example/1", "T", "D", &["one"]);
        result["age"] = json!("2 days ago");
        result["profile"] = json!({"name": "A"});
        let config = ProviderConfig {
            search: SearchConfig {
                results: vec![result.clone()],
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search-extra-snippets", &config);
        let mut without = result.clone();
        without.as_object_mut().unwrap().remove("extra_snippets");
        for query in ["q=x", "q=x&extra_snippets=false", "q=x&extra_snippets=1"] {
            let (status, body) = search(&format!("{}/web/search?{query}", server.url())).await;
            assert_eq!(status, 200);
            assert_eq!(body, json!({"web": {"results": [without]}}), "{query}");
        }
        let (status, body) = search(&format!(
            "{}/web/search?q=x&count=3&extra_snippets=true",
            server.url()
        ))
        .await;
        assert_eq!(status, 200);
        assert_eq!(body, json!({"web": {"results": [result]}}));
        finish(dir, server);
    }

    #[tokio::test]
    async fn answers_no_results_when_none_are_chosen() {
        let (dir, server) = serving("provider-search-none", &ProviderConfig::default());
        let (status, body) = search(&format!("{}/web/search?q=x", server.url())).await;
        assert_eq!(status, 200);
        assert_eq!(body, json!({"web": {"results": []}}));
        finish(dir, server);
    }

    #[tokio::test]
    async fn refuses_a_count_above_20() {
        let (dir, server) = serving("provider-search-count", &ProviderConfig::default());
        let (status, _) = search(&format!("{}/web/search?q=x&count=20", server.url())).await;
        assert_eq!(status, 200);
        let (status, body) = search(&format!("{}/web/search?q=x&count=21", server.url())).await;
        assert_eq!(status, 422);
        assert!(
            body["error"]["message"].as_str().unwrap().contains("count"),
            "{body}"
        );
        finish(dir, server);
    }

    #[tokio::test]
    async fn a_chosen_answer_comes_before_the_search() {
        let config = ProviderConfig {
            rules: vec![Rule::new("/web/search", 429, "slow down")],
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search-rule", &config);
        let response = client()
            .get(format!("{}/web/search?q=x", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 429);
        finish(dir, server);
    }

    #[tokio::test]
    async fn an_oversized_answer_sends_9_mib_and_never_ends() {
        let config = ProviderConfig {
            search: SearchConfig {
                oversized: true,
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search-oversized", &config);
        let mut response = client()
            .get(format!("{}/web/search?q=x", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert!(response.headers().get("content-length").is_none());
        let mut read = 0;
        while read < 9 * 1024 * 1024 {
            read += response.chunk().await.unwrap().unwrap().len();
        }
        assert_eq!(read, 9 * 1024 * 1024);
        let more =
            tokio::time::timeout(std::time::Duration::from_millis(300), response.chunk()).await;
        assert!(more.is_err(), "the answer ended");
        drop(response);
        finish(dir, server);
    }

    #[tokio::test]
    async fn a_broken_off_answer_drops_the_connection() {
        let config = ProviderConfig {
            search: SearchConfig {
                breaks_off: true,
                ..SearchConfig::default()
            },
            ..ProviderConfig::default()
        };
        let (dir, server) = serving("provider-search-breaks-off", &config);
        let response = client()
            .get(format!("{}/web/search?q=x", server.url()))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        assert!(response.bytes().await.is_err());
        finish(dir, server);
    }
}
