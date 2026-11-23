use serde_json::Value;

#[test]
fn s2_3_the_documented_example_has_names_and_hints_only() {
    let example: Value =
        serde_json::from_str(include_str!("../examples/list_env_variables.json")).unwrap();
    for variable in example["variables"].as_array().unwrap() {
        let mut keys: Vec<&str> = variable
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["hint", "name", "set", "used_by"]);
    }
}
