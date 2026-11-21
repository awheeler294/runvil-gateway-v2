//! Profiles and the saved selection, from outside: `GET /admin/profiles`
//! (C-7.1), `profile` in `GET /admin/status` (C-7.2), `POST
//! /admin/switch-profile` (C-7.3), `gateway.state.toml` (C-12.2), a bare
//! relaunch as Workshop's supervisor does it serving the saved selection
//! (C-3.8), and `RUNVIL_PROFILE` (S-1.2).

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    use gateway_conformance::discovery::{
        Discovery, discovery_path, log_path, settings_path, start_live,
    };
    use gateway_conformance::http::{RawResponse, post, post_shutdown, request};
    use gateway_conformance::{
        GatewayCommand, NO_HF, RunningGateway, TestHome, select_profile, state_file_beside,
    };
    use serde_json::{Value, json};

    /// For a Gateway expected to stop by itself.
    const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

    /// A home whose settings define the profiles `names`, in that order,
    /// each loading nothing, with `selected` saved as the selection.
    fn home_with(test: &str, names: &[&str], selected: Option<&str>) -> TestHome {
        let home = TestHome::new(test).unwrap();
        let settings = settings_path(&home);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let mut contents = format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"profiles-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n"
        );
        for name in names {
            write!(contents, "\n[[profile]]\nname = \"{name}\"\nmodels = []\n").unwrap();
        }
        fs::write(&settings, contents).unwrap();
        if let Some(name) = selected {
            select_profile(&settings, name).unwrap();
        }
        home
    }

    fn state_file(home: &TestHome) -> PathBuf {
        state_file_beside(&settings_path(home))
    }

    fn saved(home: &TestHome) -> Option<String> {
        fs::read_to_string(state_file(home)).ok()
    }

    fn log(home: &TestHome) -> String {
        fs::read_to_string(log_path(home)).unwrap_or_default()
    }

    /// Starts the Gateway as Workshop's supervisor relaunches it: no
    /// arguments (C-3.2, C-3.8).
    fn relaunch(home: &TestHome) -> (RunningGateway, Discovery) {
        start_live(home, GatewayCommand::new(home).like_workshop()).unwrap()
    }

    fn get(found: &Discovery, path: &str) -> Value {
        let answer = request(found.port, "GET", path, &[&found.bearer()]).unwrap();
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json().unwrap()
    }

    fn running(found: &Discovery) -> Value {
        get(found, "/admin/status")["profile"].clone()
    }

    fn switch(found: &Discovery, body: &str) -> RawResponse {
        post(
            found.port,
            "/admin/switch-profile",
            &[&found.bearer()],
            body,
        )
        .unwrap()
    }

    /// Stops the Gateway as Workshop does before a relaunch (C-3.7).
    fn shut_down(gateway: RunningGateway, found: &Discovery) {
        let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
        assert_eq!(answer.status, 202);
        assert!(gateway.wait(EXIT_TIMEOUT).unwrap().status.success());
    }

    /// Checks `answer` is the error envelope with `status` and `code`
    /// (C-11.1); its message.
    fn refused(answer: &RawResponse, status: u16, code: &str) -> String {
        assert_eq!(answer.status, status, "{}", answer.text());
        let error = &answer.json().unwrap()["error"];
        assert_eq!(error["code"], json!(code), "{}", answer.text());
        assert_eq!(error["type"], json!("invalid_request_error"));
        error["message"].as_str().unwrap().to_owned()
    }

    #[test]
    fn c7_1_c12_3_profiles_lists_the_files_profiles_in_order() {
        let home = home_with(
            "c7_1_lists_the_files_profiles",
            &["zeta", "alpha", "mid"],
            None,
        );
        let (gateway, found) = relaunch(&home);
        let answer = request(found.port, "GET", "/admin/profiles", &[&found.bearer()]).unwrap();
        assert_eq!(answer.header("content-type"), Some("application/json"));
        assert_eq!(
            answer.json().unwrap(),
            json!({"profiles": ["zeta", "alpha", "mid"]})
        );
        assert_eq!(
            request(found.port, "POST", "/admin/switch-profile", &[])
                .unwrap()
                .status,
            401
        );
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c7_3_c3_8_c12_2_c7_2_a_switch_is_saved_and_a_bare_restart_serves_it() {
        let home = home_with("c7_3_a_switch_is_saved", &["a", "b"], Some("a"));
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), json!("a"));
        let answer = switch(&found, "{\"name\": \"b\"}");
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.header("content-type"), Some("application/json"));
        assert_eq!(
            answer.json().unwrap(),
            json!({"profile": "b", "restart_required": true})
        );
        assert_eq!(saved(&home).unwrap(), "active_profile = \"b\"\n");
        // Nothing changes until the restart (S-10.26).
        assert_eq!(running(&found), json!("a"));
        shut_down(gateway, &found);
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), json!("b"));
        // The running profile again needs no restart.
        assert_eq!(
            switch(&found, "{\"name\": \"b\"}").json().unwrap(),
            json!({"profile": "b", "restart_required": false})
        );
        // No profile deletes the file; a killed Gateway relaunched bare
        // comes back with none (C-3.8).
        assert_eq!(
            switch(&found, "{\"name\": null}").json().unwrap(),
            json!({"profile": null, "restart_required": true})
        );
        assert!(!state_file(&home).exists());
        gateway.kill().unwrap();
        fs::remove_file(discovery_path(&home)).unwrap();
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), Value::Null);
        assert!(log(&home).contains("no profile: no model loads at start"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// The old bug
    /// https://github.com/cppalliance/runvil-gateway/issues/30, its own
    /// case: a profile added to `gateway.toml` after the start (not yet in
    /// effect), set active, became "No profile", which stuck after a
    /// restart. The running settings do not define it, so the switch is
    /// refused and the saved selection is untouched (C-7.3); after a
    /// restart the file's new profile is defined and can be chosen.
    #[test]
    fn c7_3_c12_2_a_profile_added_after_the_start_is_refused_and_the_selection_kept() {
        let home = home_with("c7_3_a_profile_added_after_start", &["a", "b"], Some("a"));
        let (gateway, found) = relaunch(&home);
        let settings = settings_path(&home);
        let mut contents = fs::read_to_string(&settings).unwrap();
        contents.push_str("\n[[profile]]\nname = \"new\"\nmodels = []\n");
        fs::write(&settings, &contents).unwrap();
        let message = refused(
            &switch(&found, "{\"name\": \"new\"}"),
            404,
            "profile_not_found",
        );
        assert_eq!(
            message,
            "profile \"new\" is not defined; defined profiles: a, b"
        );
        assert_eq!(saved(&home).unwrap(), "active_profile = \"a\"\n");
        assert_eq!(
            get(&found, "/admin/profiles"),
            json!({"profiles": ["a", "b"]})
        );
        assert_eq!(running(&found), json!("a"));
        shut_down(gateway, &found);
        // The restart keeps the saved profile, never "no profile".
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), json!("a"));
        assert_eq!(
            get(&found, "/admin/profiles"),
            json!({"profiles": ["a", "b", "new"]})
        );
        assert_eq!(
            switch(&found, "{\"name\": \"new\"}").json().unwrap(),
            json!({"profile": "new", "restart_required": true})
        );
        shut_down(gateway, &found);
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), json!("new"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// A selection that cannot be saved (a folder stands where the file
    /// goes) answers 500 `config_write_error` naming no path, and the log
    /// says why (C-7.3, C-11.2).
    #[test]
    fn c7_3_c11_2_a_selection_that_cannot_be_saved_is_500_config_write_error() {
        let home = home_with("c7_3_a_selection_that_cannot_be_saved", &["a"], None);
        fs::create_dir(state_file(&home)).unwrap();
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), Value::Null);
        for body in ["{\"name\": \"a\"}", "{\"name\": null}"] {
            let answer = switch(&found, body);
            assert_eq!(answer.status, 500, "{}", answer.text());
            let error = &answer.json().unwrap()["error"];
            assert_eq!(error["code"], json!("config_write_error"));
            assert_eq!(error["type"], json!("server_error"));
            let message = error["message"].as_str().unwrap();
            assert!(!message.contains("state.toml"), "{message}");
        }
        assert!(state_file(&home).is_dir());
        assert!(log(&home).contains("cannot save the profile selection"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    /// The old bug
    /// https://github.com/cppalliance/runvil-gateway/issues/30: a new
    /// profile not yet applied, set active, became "No profile", which
    /// stuck after a restart. A name the running settings do not define is
    /// refused and changes nothing, so the saved selection survives a
    /// restart.
    #[test]
    fn c7_3_c12_2_an_undefined_or_malformed_name_changes_nothing_across_a_restart() {
        let home = home_with(
            "c7_3_an_undefined_name_changes_nothing",
            &["a", "b"],
            Some("a"),
        );
        let (gateway, found) = relaunch(&home);
        let message = refused(
            &switch(&found, "{\"name\": \"new\"}"),
            404,
            "profile_not_found",
        );
        assert_eq!(
            message,
            "profile \"new\" is not defined; defined profiles: a, b"
        );
        for body in [
            "{\"name\": \"x/y\"}",
            "{\"name\": \" a\"}",
            "{\"name\": \"\"}",
            "{\"name\": 7}",
            "{}",
            "not json",
        ] {
            refused(&switch(&found, body), 400, "switch_failed");
        }
        assert_eq!(saved(&home).unwrap(), "active_profile = \"a\"\n");
        shut_down(gateway, &found);
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), json!("a"));
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn c12_2_c7_2_no_file_means_no_profile_and_a_removed_profile_warns() {
        let home = home_with("c12_2_no_file_means_no_profile", &["a"], None);
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), Value::Null);
        gateway.kill().unwrap();
        fs::remove_file(discovery_path(&home)).unwrap();
        select_profile(&settings_path(&home), "gone").unwrap();
        let (gateway, found) = relaunch(&home);
        assert_eq!(running(&found), Value::Null);
        let log = log(&home);
        assert!(
            log.contains("names the profile \"gone\", which is not defined"),
            "{log}"
        );
        // The file is left as it is.
        assert_eq!(saved(&home).unwrap(), "active_profile = \"gone\"\n");
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn s1_2_c12_2_runvil_profile_wins_and_never_writes_the_file() {
        let home = home_with("s1_2_runvil_profile_wins", &["a", "b"], Some("a"));
        let command = GatewayCommand::new(&home).env("RUNVIL_PROFILE", "b");
        let (gateway, found) = start_live(&home, command).unwrap();
        assert_eq!(running(&found), json!("b"));
        assert_eq!(saved(&home).unwrap(), "active_profile = \"a\"\n");
        gateway.kill().unwrap();
        home.remove().unwrap();
    }

    #[test]
    fn s1_2_c12_2_c3_6_profile_on_the_command_line_wins_and_never_writes_the_file() {
        let home = home_with("s1_2_profile_flag_wins", &["a", "b", "c"], Some("a"));
        let command = GatewayCommand::new(&home)
            .env("RUNVIL_PROFILE", "b")
            .arg("--profile")
            .arg("c");
        let (gateway, found) = start_live(&home, command).unwrap();
        assert_eq!(running(&found), json!("c"));
        assert_eq!(saved(&home).unwrap(), "active_profile = \"a\"\n");
        gateway.kill().unwrap();
        fs::remove_file(discovery_path(&home)).unwrap();
        let finished = GatewayCommand::new(&home)
            .arg("--profile")
            .arg("nope")
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success());
        let log = log(&home);
        assert!(
            log.contains(
                "profile \"nope\" (from --profile) is not defined; defined profiles: a, b, c"
            ),
            "{log}"
        );
        assert!(!discovery_path(&home).exists());
        home.remove().unwrap();
    }

    #[test]
    fn s1_2_runvil_profile_naming_no_profile_stops_the_start() {
        let home = home_with("s1_2_runvil_profile_naming_none", &["a", "b"], Some("a"));
        let finished = GatewayCommand::new(&home)
            .env("RUNVIL_PROFILE", "nope")
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success());
        let log = log(&home);
        assert!(
            log.contains(
                "profile \"nope\" (from RUNVIL_PROFILE) is not defined; defined profiles: a, b"
            ),
            "{log}"
        );
        assert!(!discovery_path(&home).exists());
        assert_eq!(saved(&home).unwrap(), "active_profile = \"a\"\n");
        home.remove().unwrap();
    }
}
