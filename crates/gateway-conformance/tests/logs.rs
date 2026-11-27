//! The log routes from outside (milestone 17.4, feature 28): a Gateway in
//! a temporary home whose log folder holds model server logs; the list
//! (S-21.3 to S-21.5), a read with keys hidden, the Gateway's own key
//! among them (S-21.6, S-21.8, S-21.28), following after more is written
//! (S-21.7), the export (S-21.10), and who may call them: the Settings
//! page's sign-in cookie only, never the key alone, not without a
//! credential and not from another website (S-21.2, S-3.18).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::{Read as _, Write as _};
    use std::path::PathBuf;

    use gateway_conformance::discovery::{Discovery, start_live};
    use gateway_conformance::http::{RawResponse, request};
    use gateway_conformance::{GatewayCommand, RunningGateway, TestHome};
    use serde_json::{Value, json};

    /// A key-shaped value written in a model server log before the start.
    const OLD_KEY: &str = "hf_abcdefghijklmnopqrstuvwxyz0123";

    /// The model server log written before the start.
    const MODEL_LOG: &str = "llama-org_model-58001.log";

    fn logs_dir(home: &TestHome) -> PathBuf {
        home.home().join(".runvil").join("logs")
    }

    /// A Gateway in a home whose log folder holds one model server log.
    fn start(test: &str) -> (TestHome, RunningGateway, Discovery) {
        let home = TestHome::new(test).unwrap();
        let dir = logs_dir(&home);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(MODEL_LOG),
            format!("# llama-server.exe -m model.gguf --hf-token {OLD_KEY}\nmodel loaded\n"),
        )
        .unwrap();
        let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
        (home, gateway, found)
    }

    fn finish(home: TestHome, gateway: RunningGateway) {
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// The sign-in cookie `/auth` sets, as a `Cookie:` header.
    fn cookie(found: &Discovery) -> String {
        let path = format!("/auth?key={}", found.api_key);
        let answer = request(found.port, "GET", &path, &[]).unwrap();
        assert_eq!(answer.status, 302);
        let set = answer.header("set-cookie").unwrap();
        format!("Cookie: {}", set.split(';').next().unwrap())
    }

    /// `GET path` as the Settings page sends it.
    fn as_page(found: &Discovery, cookie: &str, path: &str) -> RawResponse {
        request(
            found.port,
            "GET",
            path,
            &[cookie, "Sec-Fetch-Site: same-origin"],
        )
        .unwrap()
    }

    fn append(path: &PathBuf, text: &str) {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn s21_5_s21_6_s21_7_s21_28_list_read_and_follow_with_keys_hidden() {
        let (home, gateway, found) = start("s21_5_list_read_follow");
        let cookie = cookie(&found);
        let model_log = logs_dir(&home).join(MODEL_LOG);
        // The Gateway's own key, written in no form the rules know.
        append(&model_log, &format!("own key:{}:end\n", found.api_key));
        let listed = as_page(&found, &cookie, "/admin/logs/sources");
        assert_eq!(listed.status, 200, "{}", listed.text());
        let listed = listed.json().unwrap();
        let sources = listed["sources"].as_array().unwrap();
        assert_eq!(sources[0]["family"], "llama-server");
        assert_eq!(sources[0]["label"], MODEL_LOG);
        assert_eq!(sources[0]["is_current"], false);
        let gateway_log = sources
            .iter()
            .find(|one| one["label"] == "gateway.log")
            .unwrap();
        assert_eq!(gateway_log["family"], "gateway");
        assert_eq!(gateway_log["is_current"], true);
        assert_eq!(listed["default_source_id"], sources[0]["id"]);
        let id = sources[0]["id"].as_str().unwrap();
        let read = as_page(&found, &cookie, &format!("/admin/logs?source={id}"));
        assert_eq!(read.status, 200);
        let text = read.text();
        assert!(!text.contains(OLD_KEY), "{text}");
        assert!(!text.contains(&found.api_key), "{text}");
        let read: Value = read.json().unwrap();
        assert_eq!(read["status"], "ok");
        assert_eq!(read["reset_reason"], "initial");
        assert_eq!(
            read["lines"],
            json!([
                "# llama-server.exe -m model.gguf --hf-token <redacted>",
                "model loaded",
                "own key:<redacted>:end"
            ])
        );
        // Following: only what was written since.
        append(&model_log, "a new line\nhalf");
        let cursor = read["cursor"].as_str().unwrap();
        let path = format!("/admin/logs?source={id}&cursor={cursor}");
        let followed = as_page(&found, &cookie, &path).json().unwrap();
        assert_eq!(followed["reset"], false);
        assert_eq!(followed["lines"], json!(["a new line"]));
        finish(home, gateway);
    }

    #[test]
    fn s21_10_export_zip_has_keys_hidden() {
        let (home, gateway, found) = start("s21_10_export_zip");
        let cookie = cookie(&found);
        let model_log = logs_dir(&home).join(MODEL_LOG);
        append(&model_log, &format!("Bearer {}\n", found.api_key));
        let answer = as_page(&found, &cookie, "/admin/logs/export");
        assert_eq!(answer.status, 200);
        assert_eq!(answer.header("content-type"), Some("application/zip"));
        let disposition = answer.header("content-disposition").unwrap();
        assert!(
            disposition.starts_with("attachment; filename=\"runvil-gateway-logs-"),
            "{disposition}"
        );
        assert_eq!(
            answer.header("cache-control"),
            Some("no-store, no-cache, must-revalidate, private")
        );
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(answer.body)).unwrap();
        let mut names = Vec::new();
        for at in 0..archive.len() {
            let mut member = archive.by_index(at).unwrap();
            let name = member.name().unwrap().to_string();
            let mut text = String::new();
            member.read_to_string(&mut text).unwrap();
            assert!(!text.contains(OLD_KEY), "{name}: {text}");
            assert!(!text.contains(&found.api_key), "{name}: {text}");
            names.push(name);
        }
        assert!(
            names.contains(&format!("llama-server/{MODEL_LOG}")),
            "{names:?}"
        );
        assert!(
            names.contains(&"gateway/gateway.log".to_owned()),
            "{names:?}"
        );
        finish(home, gateway);
    }

    #[test]
    fn s21_2_s3_18_only_the_page_s_cookie_reads_the_logs() {
        let (home, gateway, found) = start("s21_2_only_the_cookie");
        let cookie = cookie(&found);
        let bearer = found.bearer();
        let x_api_key = format!("x-api-key: {}", found.api_key);
        for path in ["/admin/logs/sources", "/admin/logs", "/admin/logs/export"] {
            for key in [bearer.as_str(), x_api_key.as_str()] {
                let answer = request(found.port, "GET", path, &[key]).unwrap();
                assert_eq!(answer.status, 403, "{path}");
                let error = &answer.json().unwrap()["error"];
                assert_eq!(error["type"], "authentication_error");
                assert_eq!(error["code"], "sign_in_required");
                assert_eq!(
                    error["message"],
                    "Only the Settings page can read this: open it in a browser from the tray."
                );
            }
            // Loopback trust is on by default, and still no.
            let none = request(found.port, "GET", path, &[]).unwrap();
            assert_eq!(none.status, 401, "{path}");
            assert_eq!(none.json().unwrap()["error"]["code"], "unauthorized");
            let cross = request(
                found.port,
                "GET",
                path,
                &[
                    cookie.as_str(),
                    "Sec-Fetch-Site: same-origin",
                    "Origin: http://evil.example",
                ],
            )
            .unwrap();
            assert_eq!(cross.status, 403, "{path}");
            assert_eq!(cross.json().unwrap()["error"]["code"], "origin_not_allowed");
            assert_eq!(as_page(&found, &cookie, path).status, 200, "{path}");
        }
        finish(home, gateway);
    }
}
