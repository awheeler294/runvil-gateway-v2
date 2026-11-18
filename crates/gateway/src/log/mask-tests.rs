use super::{REDACTED, mask};

fn hidden(line: &str) -> String {
    mask(line, &[])
}

#[test]
fn s3_15_the_gateways_own_key_is_hidden_by_its_exact_value() {
    let key = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let line = format!("key {key} and again {key}.");
    assert_eq!(
        mask(&line, &[key.to_owned()]),
        format!("key {REDACTED} and again {REDACTED}.")
    );
    assert_eq!(mask("nothing here", &[String::new()]), "nothing here");
}

#[test]
fn s21_11_values_after_key_options_are_hidden() {
    assert_eq!(
        hidden("llama-server --api-key abc123 --port 8080"),
        "llama-server --api-key <redacted> --port 8080"
    );
    assert_eq!(hidden("--HF-TOKEN=abc123 x"), "--HF-TOKEN=<redacted> x");
    assert_eq!(hidden("--token  abc"), "--token  <redacted>");
    assert_eq!(
        hidden("--password=p --secret s"),
        "--password=<redacted> --secret <redacted>"
    );
    assert_eq!(hidden("--tokenizer x"), "--tokenizer x");
}

#[test]
fn s21_11_values_of_key_names_are_hidden() {
    assert_eq!(
        hidden("url?api_key=abc&x=1 token: def, Secret=ghi;"),
        "url?api_key=<redacted>&x=1 token: <redacted>, Secret=<redacted>;"
    );
    assert_eq!(hidden("password=\"p\""), "password=\"<redacted>\"");
    assert_eq!(
        hidden("passwd=p sig=s cookie: c access_token=t"),
        "passwd=<redacted> sig=<redacted> cookie: <redacted> access_token=<redacted>"
    );
    assert_eq!(hidden("tokens=5 design=x"), "tokens=5 design=x");
    assert_eq!(
        hidden("Authorization: Basic dXNlcjpwYXNz"),
        "Authorization: <redacted>"
    );
}

#[test]
fn s21_11_quoted_values_of_key_names_are_hidden_up_to_the_closing_quote() {
    assert_eq!(
        hidden(r#"login password="hunter2" ok"#),
        r#"login password="<redacted>" ok"#
    );
    assert_eq!(
        hidden("token='abc def', secret: \"x;y\" next"),
        "token='<redacted>', secret: \"<redacted>\" next"
    );
    assert_eq!(hidden(r#"passwd="a\"b" end"#), r#"passwd="<redacted>" end"#);
    assert_eq!(hidden("password=\"abc def"), "password=\"<redacted>");
    assert_eq!(hidden("password=\"\" x"), "password=\"\" x");
    assert_eq!(hidden("password='' x"), "password='' x");
    assert_eq!(hidden("password=\""), "password=\"");
    assert_eq!(
        hidden(r#"{"password":"hunter2"}"#),
        r#"{"password":"<redacted>"}"#
    );
}

#[test]
fn s21_11_bearer_values_and_address_passwords_are_hidden() {
    assert_eq!(
        hidden("Authorization: Bearer abc.def"),
        "Authorization: <redacted>"
    );
    assert_eq!(
        hidden("sent bearer   xyz, then"),
        "sent bearer   <redacted>, then"
    );
    assert_eq!(
        hidden("fetching https://user:pa55@example.com/x and http://host/y"),
        "fetching https://user:<redacted>@example.com/x and http://host/y"
    );
    assert_eq!(
        hidden("http://user@example.com/"),
        "http://user@example.com/"
    );
}

#[test]
fn s21_12_quoted_name_value_pairs_are_hidden() {
    assert_eq!(
        hidden(r#"{"api_key": "abc123"}"#),
        r#"{"api_key": "<redacted>"}"#
    );
    assert_eq!(hidden("{'hf_token':'abc'}"), "{'hf_token':'<redacted>'}");
    assert_eq!(
        hidden(r#"{"X-Api-Key" : "a\"b", "password": "p", "name": "n"}"#),
        r#"{"X-Api-Key" : "<redacted>", "password": "<redacted>", "name": "n"}"#
    );
    assert_eq!(hidden(r#"{"model": "token"}"#), r#"{"model": "token"}"#);
}

#[test]
fn s21_13_well_known_key_shapes_are_hidden() {
    let run = "abcdefghij0123456789";
    for prefix in [
        "hf_",
        "sk-",
        "sk-ant-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xoxb-",
    ] {
        assert_eq!(
            hidden(&format!("k {prefix}{run} end")),
            "k <redacted> end",
            "{prefix}"
        );
    }
    assert_eq!(hidden("hf_short"), "hf_short");
    let google = format!("AIza{}", "a".repeat(35));
    assert_eq!(hidden(&format!("({google})")), "(<redacted>)");
    assert_eq!(hidden("AKIAABCDEFGHIJ012345 x"), "<redacted> x");
    assert_eq!(hidden("ASIAabcdefghij012345"), "ASIAabcdefghij012345");
    assert_eq!(
        hidden("jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl ok"),
        "jwt <redacted> ok"
    );
    assert_eq!(hidden("eyJonly"), "eyJonly");
}

#[test]
fn s21_26_groq_and_xai_key_shapes_are_hidden() {
    assert_eq!(hidden("gsk_abcdefghij0123456789"), REDACTED);
    assert_eq!(hidden("key=xai-abcdefghij0123456789"), "key=<redacted>");
    assert_eq!(hidden("xai-short"), "xai-short");
}

#[test]
fn lines_without_keys_and_other_scripts_are_left_alone() {
    let line = "INFO serving on http://127.0.0.1:8080 – ünïcode ✓";
    assert_eq!(hidden(line), line);
}
