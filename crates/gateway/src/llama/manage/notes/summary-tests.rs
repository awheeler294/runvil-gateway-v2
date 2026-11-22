use super::*;

#[test]
fn s13_29_summary_is_first_line_as_plain_text() {
    let notes = "\n  ** server : add `--foo`  [option](https://github.com/ggml-org/llama.cpp/pull/1)\t now **\nsecond line\n";
    assert_eq!(first_line(notes), Some(notes.lines().nth(1).unwrap_or("")));
    assert_eq!(
        summary(first_line(notes).unwrap_or("")),
        "server : add --foo option now"
    );
    assert_eq!(first_line(" \n\t\n"), None);
    assert_eq!(summary("[a](b) and [c]"), "a and [c]");
}

#[test]
fn s13_30_only_github_links_are_links_and_text_stays_json() {
    let line = "<script>x</script> [PR](https://github.com/ggml-org/llama.cpp/pull/2) [bad](https://evil.example/x) [also](http://github.com/x) see https://github.com/ggml-org/llama.cpp/issues/3.";
    let found = links(line);
    assert_eq!(
        found,
        vec![
            Link {
                label: "PR".to_owned(),
                url: "https://github.com/ggml-org/llama.cpp/pull/2".to_owned(),
            },
            Link {
                label: "https://github.com/ggml-org/llama.cpp/issues/3".to_owned(),
                url: "https://github.com/ggml-org/llama.cpp/issues/3".to_owned(),
            },
        ]
    );
    // The script stays text in the summary; other links become their label.
    assert_eq!(
        summary(line),
        "<script>x</script> PR bad also see https://github.com/ggml-org/llama.cpp/issues/3."
    );
    assert!(is_github("https://github.com/ggml-org"));
    assert!(!is_github("https://github.com.evil.example/"));
    assert!(!is_github("https://GITHUB.com/x"));
}

#[test]
fn s13_29_summary_of_a_long_unfinished_line_is_quick() {
    // One pass over the line: four million `[` with no `](...)` after.
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let line = "[".repeat(4_000_000);
        let _ = send.send((summary(&line).len(), links(&line).len()));
    });
    let done = receive.recv_timeout(std::time::Duration::from_secs(2));
    assert_eq!(done, Ok((4_000_000, 0)));
    // Links still read as before around unfinished ones.
    assert_eq!(summary("[a] [[b](u) [c](d"), "[a] [b [c](d");
    assert_eq!(summary("x [a]b [c](u)"), "x [a]b c");
}

#[test]
fn s13_29_summary_never_keeps_the_markup_it_strips() {
    assert_eq!(summary("a*`*b"), "ab");
    assert_eq!(summary("a`**`*b c***`*d"), "a*b cd");
}
