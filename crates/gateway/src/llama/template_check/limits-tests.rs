//! S-11.20's time and size promise against hostile templates: each is
//! refused quickly, never by overflowing the stack, and realistic large
//! templates still pass (the 13.3 review).

use std::time::{Duration, Instant};

use super::super::check;
use super::{MAX_ARITHMETIC, MAX_ELIFS, MAX_OPERATORS, MAX_TOKENS};

/// The largest template S-11.18 allows.
const LIMIT: usize = 524_288;

/// The time S-11.20 allows.
const ALLOWED: Duration = Duration::from_secs(3);

/// `check(template)` and how long it took.
fn timed(template: &str) -> (Result<(), String>, Duration) {
    let started = Instant::now();
    let found = check(template);
    (found, started.elapsed())
}

/// A chat template in the shape of a common one with tools and thinking.
const TOOLS: &str = r##"{%- if tools %}
    {{- '<|im_start|>system\n' }}
    {%- if messages[0].role == 'system' %}
        {{- messages[0].content + '\n\n' }}
    {%- endif %}
    {{- "# Tools\n\nYou may call one or more functions.\n<tools>" }}
    {%- for tool in tools %}
        {{- "\n" }}
        {{- tool | tojson }}
    {%- endfor %}
    {{- "\n</tools>\n" }}
{%- elif messages[0].role == 'system' %}
    {{- '<|im_start|>system\n' + messages[0].content + '<|im_end|>\n' }}
{%- endif %}
{%- set ns = namespace(multi_step_tool=true, last_query_index=messages|length - 1) %}
{%- for message in messages[::-1] %}
    {%- set index = (messages|length - 1) - loop.index0 %}
    {%- if ns.multi_step_tool and message.role == "user" and message.content is string and not(message.content.startswith('<tool_response>') and message.content.endswith('</tool_response>')) %}
        {%- set ns.multi_step_tool = false %}
        {%- set ns.last_query_index = index %}
    {%- endif %}
{%- endfor %}
{%- for message in messages %}
    {%- if (message.role == "user") or (message.role == "system" and not loop.first) %}
        {{- '<|im_start|>' + message.role + '\n' + message.content + '<|im_end|>' + '\n' }}
    {%- elif message.role == "assistant" %}
        {%- set content = message.content %}
        {%- if '</think>' in content %}
            {%- set reasoning = content.split('</think>')[0].rstrip('\n').split('<think>')[-1].lstrip('\n') %}
            {%- set content = content.split('</think>')[-1].lstrip('\n') %}
        {%- endif %}
        {%- if loop.index0 > ns.last_query_index and (loop.last or reasoning) %}
            {{- '<|im_start|>' + message.role + '\n<think>\n' + reasoning.strip('\n') + '\n</think>\n\n' + content.lstrip('\n') }}
        {%- else %}
            {{- '<|im_start|>' + message.role + '\n' + content }}
        {%- endif %}
        {%- if message.tool_calls %}
            {%- for tool_call in message.tool_calls %}
                {%- if (loop.first and content) or (not loop.first) %}{{- '\n' }}{%- endif %}
                {%- if tool_call.function %}{%- set tool_call = tool_call.function %}{%- endif %}
                {{- '<tool_call>\n{"name": "' }}{{- tool_call.name }}{{- '", "arguments": ' }}
                {%- if tool_call.arguments is string %}{{- tool_call.arguments }}{%- else %}{{- tool_call.arguments | tojson }}{%- endif %}
                {{- '}\n</tool_call>' }}
            {%- endfor %}
        {%- endif %}
        {{- '<|im_end|>\n' }}
    {%- elif message.role == "tool" %}
        {%- if loop.first or (messages[loop.index0 - 1].role != "tool") %}{{- '<|im_start|>user' }}{%- endif %}
        {{- '\n<tool_response>\n' }}{{- message.content }}{{- '\n</tool_response>' }}
        {%- if loop.last or (messages[loop.index0 + 1].role != "tool") %}{{- '<|im_end|>\n' }}{%- endif %}
    {%- endif %}
{%- endfor %}
{%- if add_generation_prompt %}
    {{- '<|im_start|>assistant\n' }}
    {%- if enable_thinking is defined and enable_thinking is false %}{{- '<think>\n\n</think>\n\n' }}{%- endif %}
{%- endif %}
"##;

/// A chat template in the shape of one with headers, dates and macros.
const HEADERS: &str = r#"{{- bos_token }}
{%- macro header(role) -%}<|start_header_id|>{{ role }}<|end_header_id|>{{ "\n\n" }}{%- endmacro -%}
{%- if custom_tools is defined %}{%- set tools = custom_tools %}{%- endif %}
{%- if not tools_in_user_message is defined %}{%- set tools_in_user_message = true %}{%- endif %}
{%- if not date_string is defined %}{%- set date_string = "26 Jul 2024" %}{%- endif %}
{%- if messages[0]['role'] == 'system' %}
    {%- set system_message = messages[0]['content']|trim %}
    {%- set messages = messages[1:] %}
{%- else %}
    {%- set system_message = "" %}
{%- endif %}
{{- header("system") }}
{{- "Cutting Knowledge Date: December 2023\n" }}
{{- "Today Date: " + date_string + "\n\n" }}
{{- system_message }}
{{- "<|eot_id|>" }}
{%- for message in messages %}
    {%- if not (message.role == 'ipython' or message.role == 'tool' or 'tool_calls' in message) %}
        {{- header(message['role']) + message['content'] | trim + '<|eot_id|>' }}
    {%- elif 'tool_calls' in message %}
        {%- set tool_call = message.tool_calls[0].function %}
        {{- header('assistant') -}}
        {{- '{"name": "' + tool_call.name + '", ' + '"parameters": ' + tool_call.arguments | tojson + "}" + "<|eot_id|>" }}
    {%- else %}
        {{- header("ipython") }}
        {%- if message.content is mapping or message.content is iterable %}{{- message.content | tojson }}{%- else %}{{- message.content }}{%- endif %}
        {{- "<|eot_id|>" }}
    {%- endif %}
{%- endfor %}
{%- if add_generation_prompt %}{{- header('assistant') }}{%- endif %}
"#;

/// A short template with the generation block and a role check.
const GENERATION: &str = "{% for message in messages %}{% if message['role'] == 'user' %}{{ '<|user|>\\n' + message['content'] + eos_token }}{% elif message['role'] == 'system' %}{{ '<|system|>\\n' + message['content'] + eos_token }}{% elif message['role'] == 'assistant' %}{{ '<|assistant|>\\n' }}{% generation %}{{ message['content'] + eos_token }}{% endgeneration %}{% else %}{{ raise_exception('Unknown role: ' ~ message['role']) }}{% endif %}{% if loop.last and add_generation_prompt %}{{ '<|assistant|>' }}{% endif %}{% endfor %}";

#[test]
fn s11_20_realistic_templates_pass() {
    for template in [TOOLS, HEADERS, GENERATION] {
        assert_eq!(check(template), Ok(()));
    }
}

#[test]
fn s11_20_a_realistic_template_filling_the_limit_passes_in_time() {
    let mut template = String::new();
    while template.len() + TOOLS.len() <= LIMIT {
        template.push_str(TOOLS);
    }
    let (found, took) = timed(&template);
    assert_eq!(found, Ok(()));
    assert!(took < ALLOWED, "{took:?}");
}

/// The hostile templates of the 13.3 review, each with its name.
fn hostile() -> Vec<(&'static str, String)> {
    let chain = |start: &str, link: &str, end: &str| format!("{start}{}{end}", link.repeat(30_000));
    vec![
        ("unary minus", format!("{{{{ {}x }}}}", "-".repeat(10_000))),
        (
            "elif",
            format!("{{% if x %}}{}{{% endif %}}", "{% elif x %}".repeat(2_000)),
        ),
        ("plus", chain("{{ x", "+x", " }}")),
        ("filters", chain("{{ x", "|f", " }}")),
        ("attributes", chain("{{ x", ".a", " }}")),
        ("not", chain("{{ ", "not ", "x }}")),
        ("if else", chain("{{ x", " if x else x", " }}")),
        ("and", chain("{{ x", " and x", " }}")),
        ("slices", chain("{{ x", "[1:2]", " }}")),
        ("in a statement", chain("{% set y = x", "+x", " %}")),
    ]
}

#[test]
fn s11_20_hostile_templates_are_refused_quickly() {
    for (name, template) in hostile() {
        assert!(template.len() <= LIMIT, "{name}: {}", template.len());
        let (found, took) = timed(&template);
        let found = found.unwrap_err();
        assert!(
            found.starts_with("Line 1: syntax error: "),
            "{name}: {found}"
        );
        assert!(took < Duration::from_millis(500), "{name}: {took:?}");
    }
}

#[test]
fn s11_20_the_limits_count_per_tag_and_per_template() {
    // At the limit: checked as usual.
    let at = format!("{{{{ x{} }}}}", "|f".repeat(MAX_OPERATORS));
    assert_eq!(check(&at), Ok(()));
    let over = format!("{{{{ x{} }}}}", "|f".repeat(MAX_OPERATORS + 1));
    assert_eq!(
        check(&format!("a\n{over}")).unwrap_err(),
        format!(
            "Line 2: syntax error: this tag is too complex to check (more than {MAX_OPERATORS} operators, filters, attributes and subscripts)"
        )
    );
    // The arithmetic operators, unary `-` included, have a lower limit of
    // their own, counted together in one tag (KNOWN-PROBLEMS.md, 14.4's
    // push); the other operators beside them count only towards the first.
    let every = "+x-x*x/x//x**x%x~x".repeat(MAX_ARITHMETIC / 8);
    assert_eq!(check(&format!("{{{{ x{every} }}}}")), Ok(()));
    let others = "|f".repeat(MAX_OPERATORS - MAX_ARITHMETIC);
    let mixed = format!("{{{{ {}x{others} }}}}", "-".repeat(MAX_ARITHMETIC));
    assert_eq!(check(&mixed), Ok(()));
    let over = format!("a\n\n{{{{ {}x }}}}", "-".repeat(MAX_ARITHMETIC + 1));
    assert_eq!(
        check(&over).unwrap_err(),
        format!(
            "Line 3: syntax error: this tag is too complex to check (more than {MAX_ARITHMETIC} arithmetic operators: + - * / // ** % ~)"
        )
    );
    for link in ["+x", "-x", "*x", "/x", "//x", "**x", "%x", "~x"] {
        let over = format!("{{{{ x{} }}}}", link.repeat(MAX_ARITHMETIC + 1));
        assert!(check(&over).unwrap_err().contains("arithmetic"), "{link}");
    }
    // Symbols inside strings do not count.
    let quoted = format!("{{{{ '{}' }}}}", "+".repeat(MAX_OPERATORS * 2));
    assert_eq!(check(&quoted), Ok(()));
    let elifs = |count: usize| {
        format!(
            "{{% if x %}}\n{}{{% endif %}}",
            "{% elif x %}\n".repeat(count)
        )
    };
    assert_eq!(check(&elifs(MAX_ELIFS)), Ok(()));
    assert_eq!(
        check(&elifs(MAX_ELIFS + 1)).unwrap_err(),
        format!(
            "Line {}: syntax error: this template has more than {MAX_ELIFS} elif branches open at once",
            MAX_ELIFS + 2
        )
    );
    // Counted over the `if`s open at once, so nested `if`s cannot
    // multiply them (each `elif` nests one level deeper).
    let nested = format!(
        "{{% if a %}}{}{{% if b %}}{}{{% endif %}}{{% endif %}}",
        "{% elif x %}".repeat(MAX_ELIFS / 2),
        "{% elif x %}".repeat(MAX_ELIFS / 2)
    );
    assert_eq!(check(&nested), Ok(()));
    let too_many = format!(
        "{{% if a %}}{}{{% if b %}}{}{{% endif %}}{{% endif %}}",
        "{% elif x %}".repeat(MAX_ELIFS / 2),
        "{% elif x %}".repeat(MAX_ELIFS / 2 + 1)
    );
    assert!(check(&too_many).unwrap_err().contains("more than"));
    // A backstop on the tokens of one tag.
    let flat = format!("{{{{ [{}] }}}}", "1,".repeat(MAX_TOKENS));
    assert_eq!(
        check(&flat).unwrap_err(),
        format!(
            "Line 1: syntax error: this tag is too long to check (more than {MAX_TOKENS} tokens)"
        )
    );
    let flat = format!("{{{{ [{}] }}}}", "1,".repeat(MAX_TOKENS / 2 - 2));
    assert_eq!(check(&flat), Ok(()));
}

#[test]
fn s11_20_the_worst_admitted_template_fills_the_limit_in_time() {
    // Tags at the limits, as many as fit: every kind of chain, and mixes.
    let mixed = "+-x.a[1:2]|f and not x".repeat(MAX_OPERATORS / 7);
    let arithmetic = |link: &str| format!("{{{{ x{} }}}}\n", link.repeat(MAX_ARITHMETIC));
    let others = MAX_OPERATORS - MAX_ARITHMETIC;
    let tags = [
        arithmetic("+x"),
        arithmetic("-x"),
        arithmetic("*x"),
        arithmetic("/x"),
        arithmetic("//x"),
        arithmetic("**x"),
        arithmetic("%x"),
        arithmetic("~x"),
        format!("{{{{ {}x }}}}\n", "-".repeat(MAX_ARITHMETIC)),
        format!(
            "{{{{ x{}{} }}}}\n",
            "*x".repeat(MAX_ARITHMETIC),
            " or x".repeat(others)
        ),
        format!(
            "{{{{ {}x{} }}}}\n",
            "-".repeat(MAX_ARITHMETIC),
            " and x".repeat(others)
        ),
        format!("{{{{ x{} }}}}\n", "|f".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", ".a".repeat(MAX_OPERATORS)),
        format!("{{{{ {}x }}}}\n", "not ".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", " and x".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", " or x".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", "==x".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", "[1:2]".repeat(MAX_OPERATORS)),
        format!("{{{{ x{} }}}}\n", " if x else x".repeat(MAX_OPERATORS / 2)),
        format!("{{{{ x{mixed} }}}}\n"),
    ];
    for tag in tags {
        let template = tag.repeat(LIMIT / tag.len());
        let (found, took) = timed(&template);
        let name = tag.get(..24).unwrap_or_default();
        assert_eq!(found, Ok(()), "{name}");
        assert!(took < ALLOWED, "{name}: {took:?}");
    }
    // The most `elif`s, inside `if`s nested as deep as the parser allows,
    // and tags of the most tokens filling the rest.
    let template = format!(
        "{}{}{}",
        "{% if x %}".repeat(140),
        "{% elif x %}".repeat(MAX_ELIFS),
        "{% endif %}".repeat(140)
    );
    let flat = format!("{{{{ [{}] }}}}\n", "1,".repeat(MAX_TOKENS / 2 - 2));
    let room = LIMIT - template.len();
    let template = template + &flat.repeat(room / flat.len());
    let (found, took) = timed(&template);
    assert_eq!(found, Ok(()));
    assert!(took < ALLOWED, "{took:?}");
}

/// The re-review's tags that hid from a hand-made scanner: one after a
/// nested map's `}}` (A), and one after a raw block whose `"` looked like
/// the start of a string (B); and a mention of a statement in a string
/// after a nested map (C).
fn hidden(minus: usize) -> [String; 3] {
    let chain = "-".repeat(minus);
    [
        format!("{{{{ {{'a':{{'a':1}}}} ~ {chain}x }}}}"),
        format!("{{% raw %}}{{{{ \" {{% endraw %}}{{{{ {chain}x }}}}{{# \" }}}} #}}"),
        "{{ {'a':{'b':1}} ~ '{% include %}' }}".to_owned(),
    ]
}

#[test]
fn s11_20_tags_are_split_as_the_parser_splits_them() {
    let [a, b, c] = hidden(10);
    // What minijinja's own parser makes of them, and the check agrees.
    for template in [&a, &b, &c] {
        assert!(
            minijinja::Environment::new()
                .template_from_str(template)
                .is_ok(),
            "{template}"
        );
    }
    assert_eq!(check(&a), Ok(()));
    assert_eq!(check(&c), Ok(()));
    // B holds a raw block, which llama.cpp cannot run.
    assert!(
        check(&b)
            .unwrap_err()
            .starts_with("Line 1: 'raw' can't be used")
    );
    // Over the limit, the hidden tag is counted, quickly, at any size.
    for minus in [MAX_ARITHMETIC + 1, 20_000, 200_000] {
        let [a, b, _] = hidden(minus);
        for template in [a, b] {
            let (found, took) = timed(&template);
            assert_eq!(
                found.unwrap_err(),
                format!(
                    "Line 1: syntax error: this tag is too complex to check (more than {MAX_ARITHMETIC} arithmetic operators: + - * / // ** % ~)"
                ),
                "{minus}"
            );
            assert!(took < Duration::from_millis(500), "{minus}: {took:?}");
        }
    }
}

#[test]
fn s11_20_nested_ifs_cannot_multiply_elifs() {
    let template = format!(
        "{}{}",
        format!("{{% if x %}}{}", "{% elif x %}".repeat(200)).repeat(150),
        "{% endif %}".repeat(150)
    );
    assert!(template.len() <= LIMIT);
    let (found, took) = timed(&template);
    assert!(found.unwrap_err().contains("elif branches"));
    assert!(took < Duration::from_millis(500), "{took:?}");
}

#[test]
fn s11_20_a_generation_block_counts_as_an_if_for_its_elifs() {
    let template = format!(
        "{{%generation%}}{}{{%endgeneration%}}",
        "{%elif x%}".repeat(52_000)
    );
    assert!(template.len() <= LIMIT);
    let (found, took) = timed(&template);
    assert!(found.unwrap_err().contains("elif branches open at once"));
    assert!(took < Duration::from_millis(500), "{took:?}");
    // Closed, it gives its branches back.
    let ok = format!(
        "{{% generation %}}{{% if a %}}{}{{% endif %}}{{% endgeneration %}}",
        "{% elif x %}".repeat(MAX_ELIFS)
    );
    assert_eq!(check(&ok), Ok(()));
}
