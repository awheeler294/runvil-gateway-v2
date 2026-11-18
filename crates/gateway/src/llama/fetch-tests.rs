use super::download_request;
use crate::llama::github::{Asset, GitHub};

#[test]
fn s13_8_a_file_download_never_carries_the_token() {
    let github = GitHub::new(None, Some("secret-token")).unwrap();
    let asset = Asset {
        name: "llama-b12503-bin-win-vulkan-x64.zip".to_owned(),
        size: 1,
        digest: None,
        browser_download_url: "https://api.github.com/download/x.zip".to_owned(),
    };
    let request = download_request(github.client(), &asset).build().unwrap();
    assert!(request.headers().get("authorization").is_none());
    assert_eq!(
        request.url().as_str(),
        "https://api.github.com/download/x.zip"
    );
}
