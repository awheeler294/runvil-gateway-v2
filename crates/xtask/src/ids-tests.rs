use super::{Id, defined_ids, ids_in_name, test_functions};

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

#[test]
fn ids_parse_and_print() {
    assert_eq!(id("S-2.17").to_string(), "S-2.17");
    assert_eq!(id("C-12.5").test_prefix(), "c12_5_");
    for bad in [
        "S-2", "X-1.1", "S-1.1a", "S-01.1", "S-1.", "s-1.1", "S-1.1 ",
    ] {
        assert_eq!(Id::parse(bad), None, "{bad}");
    }
}

#[test]
fn ids_sort_by_document_then_number() {
    let mut ids = [
        id("E-1.1"),
        id("C-1.10"),
        id("S-10.1"),
        id("C-1.2"),
        id("S-2.1"),
    ];
    ids.sort();
    let shown: Vec<String> = ids.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["S-2.1", "S-10.1", "C-1.2", "C-1.10", "E-1.1"]);
}

#[test]
fn only_level_three_headings_outside_code_define_ids() {
    let text = "\
# S-9.9 a title
### S-1.1 Start-up order
Related. S-1.2, C-3.4.
#### S-9.8 too deep
### S-1.2
```
### S-9.7 in a code block
```
- ### S-9.6 not at the start
### Not an ID S-9.5
### S-1.10 Ten
";
    let ids = defined_ids("SPEC.md", 'S', text).unwrap();
    assert_eq!(ids.live, [id("S-1.1"), id("S-1.2"), id("S-1.10")]);
    assert!(ids.removed.is_empty());
}

#[test]
fn a_heading_ending_removed_is_kept_apart() {
    let text = "\
### C-16.2 Kept
### C-16.3 Existing Gateway's conventions (removed)
### C-16.4 Removed only in the middle (removed) of the title
### C-16.5 Trailing spaces (removed)
### C-16.6 (Removed)
";
    let ids = defined_ids("COMPATIBILITY.md", 'C', text).unwrap();
    assert_eq!(ids.live, [id("C-16.2"), id("C-16.4"), id("C-16.6")]);
    assert_eq!(ids.removed, [id("C-16.3"), id("C-16.5")]);
    // A removed ID still counts once: defining it again is an error.
    let twice = defined_ids(
        "COMPATIBILITY.md",
        'C',
        "### C-16.3 x (removed)\n### C-16.3 y\n",
    )
    .unwrap_err();
    assert!(
        twice.contains("line 2 defines C-16.3 a second time"),
        "{twice}"
    );
}

#[test]
fn a_wrong_letter_or_a_repeat_is_an_error() {
    let wrong = defined_ids("SPEC.md", 'S', "### C-1.1 x\n").unwrap_err();
    assert!(wrong.contains("SPEC.md line 1 defines C-1.1"), "{wrong}");
    let twice = defined_ids("SPEC.md", 'S', "### S-1.1 x\n\n### S-1.1 y\n").unwrap_err();
    assert!(
        twice.contains("line 3 defines S-1.1 a second time"),
        "{twice}"
    );
}

#[test]
fn test_names_give_their_leading_ids() {
    assert_eq!(
        ids_in_name("c3_4_launch_with_workshop_lock_held").unwrap(),
        [id("C-3.4")]
    );
    assert_eq!(
        ids_in_name("c3_3_c3_5_two_launches").unwrap(),
        [id("C-3.3"), id("C-3.5")]
    );
    assert_eq!(ids_in_name("c1_10_x").unwrap(), [id("C-1.10")]);
    assert_eq!(ids_in_name("c1_1_x").unwrap(), [id("C-1.1")]);
    assert_eq!(ids_in_name("s10_12").unwrap(), [id("S-10.12")]);
    assert_eq!(ids_in_name("e1_2_then_s1_1").unwrap(), [id("E-1.2")]);
    for none in ["safeguard_on", "e2e_check", "s1_x", "s_1_1", "c1_1x"] {
        assert!(ids_in_name(none).unwrap().is_empty(), "{none}");
    }
    for zero in ["c1_01_x", "s01_1", "e00_1_x"] {
        let error = ids_in_name(zero).unwrap_err();
        assert!(error.contains("leading zero"), "{zero}: {error}");
    }
    assert_eq!(
        ids_in_name("c1_01_x").unwrap_err(),
        "c1_01 has a leading zero; write it c1_1"
    );
}

#[test]
fn test_functions_are_found_by_their_attribute() {
    let source = r#"
#[cfg(test)]
mod tests {
    fn helper_s1_1() {}

    #[test]
    fn s1_1_first() {}

    #[tokio::test(flavor = "current_thread")]
    async fn s1_2_second() {}

    #[test]
    #[should_panic(expected = "fn s9_9 in a string")]
    fn s1_3_third() {}

    #[cfg(test)]
    fn not_a_test() {}

    #[test_case(1)]
    fn not_a_test_either() {}
}
"#;
    let names: Vec<(String, usize)> = test_functions(source)
        .into_iter()
        .map(|test| (test.name, test.line))
        .collect();
    let expected = [("s1_1_first", 7), ("s1_2_second", 10), ("s1_3_third", 14)];
    let expected: Vec<(String, usize)> = expected
        .iter()
        .map(|(name, line)| ((*name).to_owned(), *line))
        .collect();
    assert_eq!(names, expected);
}
