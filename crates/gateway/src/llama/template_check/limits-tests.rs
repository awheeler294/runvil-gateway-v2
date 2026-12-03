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

/// A running "ledger" of notes: an instrument list written out with
/// `tojson`, notes listed newest first (`[::-1]`) with a tally kept in a
/// `namespace` filled inside the loop, `trim`, `length`, `is string`,
/// `is iterable`, `is defined`, `.startswith`, `.split`, subscripts and
/// attribute chains (`tools[0].function.name`), `loop.first` and
/// `loop.index0`, and a refusal with `raise_exception`. Written fresh for
/// this repo, not based on any model's template.
const TOOLS: &str = r#"{{ bos_token }}{% set shown = messages|length %}{% set shown = shown + 1 %}
{%- set tally = namespace(chars=0, flagged=0, latest='none') -%}
{%- if tools is defined and tools is iterable and tools | length > 0 -%}
    {{- 'INSTRUMENTS ' ~ tools | length ~ ' first=' ~ tools[0].function.name ~ '\\n' -}}
    {%- for tool in tools -%}
        {{- loop.index0 ~ ') ' ~ tool.function.name ~ ' ' -}}
        {{- '<spec>' + tool.function | tojson + '</spec>' ~ "\n" -}}
    {%- endfor -%}
{%- endif -%}
{%- for note in messages[::-1] -%}
    {%- if note.content is string -%}
        {%- set body = note.content | trim -%}
    {%- elif note.content is iterable -%}
        {%- set body = note.content | map(attribute='text') | join(' ') | trim -%}
    {%- else -%}
        {{- raise_exception('a note must be text or a list of parts') -}}
    {%- endif -%}
    {%- set tally.chars = tally.chars + body | length -%}
    {%- if body.startswith('!') -%}
        {%- set tally.flagged = tally.flagged + 1 -%}
    {%- endif -%}
    {%- if loop.first -%}
        {%- set tally.latest = note.role -%}
    {%- endif -%}
    {{- '#' ~ loop.index0 ~ ' [' ~ note.role ~ '] ' ~ body.split('\\n')[0] ~ '\\n' -}}
    {%- if note.tool_calls is defined and note.tool_calls -%}
        {{- ' call ' + note.tool_calls[0].function.name + ' ' + note.tool_calls[0].function.arguments | tojson + '\\n' -}}
    {%- endif -%}
{%- endfor -%}
{{- "TALLY chars=" ~ tally.chars ~ ' flagged=' ~ tally.flagged ~ ' latest=' ~ tally.latest ~ ' shown=' ~ shown ~ "\n" -}}
{%- if add_generation_prompt -%}
    {{- 'NEXT NOTE: ' -}}
{%- endif -%}"#;

/// A "report card": two macros with arguments (one called inside a `+`
/// expression), an `if`/`elif` chain of four `elif`s, nested `if`s, the
/// tests `is not defined`, `not x is defined`, `is mapping`, `is false`,
/// `'key' in mapping`, `not(...)` with no space, `and`/`or` chains, the
/// filters `default`, `trim`, `tojson` and `length`, the string methods
/// `.strip()`, `.strip('\n')`, `.rstrip('\n')`, `.endswith` and `.split`,
/// and the slices `[1:]`, `[-1]` and `[0]`. Written fresh for this repo,
/// not based on any model's template.
const HEADERS: &str = r"{%- macro banner(label, width) -%}
    {{- '== ' + label | upper + ' ' + '=' * width + '\\n' -}}
{%- endmacro -%}
{%- macro grade(points, outof) -%}
    {%- if outof == 0 -%}n/a
    {%- elif points * 100 >= outof * 90 -%}A
    {%- elif points * 100 >= outof * 80 -%}B
    {%- elif points * 100 >= outof * 70 -%}C
    {%- elif points * 100 >= outof * 60 -%}D
    {%- else -%}F
    {%- endif -%}
{%- endmacro -%}
{%- set card = namespace(total=0, rows=0, cap=40 * 2) -%}
{%- if title is not defined or title is false -%}
    {%- set title = 'Untitled card' -%}
{%- endif -%}
{%- if not heading is defined -%}
    {%- set heading = title -%}
{%- endif -%}
{{- banner(heading | trim, 4) + banner('card of ' + (student | default('an unnamed pupil')), 2) -}}
{%- if meta is defined and meta is mapping -%}
    {%- if 'student' in meta and not(meta.student is false) or 'class' in meta -%}
        {{- 'Meta ' + meta | tojson + '\\n' -}}
    {%- endif -%}
{%- endif -%}
{%- for row in messages -%}
    {%- if loop.index0 == 0 and row.role == 'system' -%}
        {{- 'Preface: ' + row.content.strip() + '\\n' -}}
    {%- else -%}
        {%- set text = row.content.strip('\\n') -%}
        {%- set card.rows = card.rows + 1 -%}
        {%- set card.total = card.total + text|length -%}
        {%- if text.endswith('?') -%}
            {{- '(' ~ loop.index0 ~ ') ' ~ row.role ~ ' asks: ' ~ text.rstrip('\\n') ~ '\\n' -}}
        {%- else -%}
            {{- '(' ~ loop.index0 ~ ') ' ~ row.role ~ ': ' ~ text.rstrip('\\n') ~ '\\n' -}}
        {%- endif -%}
    {%- endif -%}
    {%- if not loop.last -%}{{- ' then ' + messages[loop.index0 + 1].role + '\n' -}}{%- endif -%}
{%- endfor -%}
{{- 'Opening words: ' + messages[0].content.split(' ')[1:] | join(' ') + '\\n' -}}
{{- 'Last speaker: ' + messages[-1].role + '\\n' -}}
{{- 'Grade: ' + grade(card.total, card.rows * 40) -}}";

/// A strict turn-order checker: a `namespace` field says which role must
/// speak next, a wrong one is refused with `raise_exception`, assistant text
/// sits in a `{% generation %}` block, with `trim`, `not(...)`,
/// `loop.first`, `loop.last`, `loop.index0` and `add_generation_prompt`.
/// Written fresh for this repo, not based on any model's template.
const GENERATION: &str = r"{%- set seq = namespace(expect='user', turns=0) -%}
{%- for m in messages -%}
    {%- if m.content is not string -%}
        {%- if m.content is mapping or m.content is iterable -%}
            {{- raise_exception('content must be plain text') -}}
        {%- endif -%}
    {%- endif -%}
    {%- if loop.first and m.role == 'system' -%}
        {{- '<<' + m.content | trim + '>>\\n' -}}
    {%- elif m.role == seq.expect and m.role == 'user' -%}
        {{- '[U] ' + m.content + '\\n' -}}
        {%- set seq.expect = 'assistant' -%}
        {%- set seq.turns = seq.turns + 1 -%}
    {%- elif m.role == seq.expect -%}
        {{- '[A] ' -}}{% generation %}{{- m['content'] -}}{% endgeneration %}{{- '\\n' -}}
        {%- set seq.expect = 'user' -%}
    {%- else -%}
        {{- raise_exception('role ' + m['role'] + ' out of order at message ' ~ loop.index0 ~ ', wanted ' + seq.expect) -}}
    {%- endif -%}
    {%- if loop.last and add_generation_prompt and not(seq.expect == 'user') -%}
        {{- '[A] ' -}}
    {%- endif -%}
    {% if loop.last %}{{ eos_token }}{% endif %}
{%- endfor -%}";

#[test]
fn s11_20_realistic_templates_pass() {
    for template in [TOOLS, HEADERS, GENERATION] {
        assert_eq!(check(template), Ok(()));
    }
    // Each construct is counted over the three templates together, exactly
    // as written, so removing any one fails here, not silently.
    let all = [TOOLS, HEADERS, GENERATION].join("\n");
    let counts: &[(&str, usize)] = &[
        // Slices, subscripts, attribute chains.
        ("[::-1]", 1),
        ("[1:]", 1),
        ("[-1]", 1),
        ("[0]", 5),
        ("tools[0].function.name", 1),
        ("note.tool_calls[0].function.name", 1),
        ("messages[0].content.split(", 1),
        // Namespaces with a field set inside a loop.
        ("namespace(", 3),
        ("{%- set tally.chars =", 1),
        ("{%- set card.total =", 1),
        ("{%- set seq.expect =", 2),
        // Filters, and a filter bound inside a concatenation.
        ("| trim", 4),
        ("| tojson", 3),
        ("| tojson + '", 3),
        ("| length", 3),
        ("| default(", 1),
        // String methods, with and without arguments.
        (".strip()", 1),
        (".strip('\\\\n')", 1),
        (".rstrip('\\\\n')", 2),
        (".startswith(", 1),
        (".endswith(", 1),
        (".split(", 2),
        // Tests.
        (" is defined", 4),
        ("not heading is defined", 1),
        (" is not defined", 1),
        (" is string", 1),
        (" is mapping", 2),
        (" is iterable", 3),
        (" is false", 2),
        // Membership, `not(`, `and` / `or` chains.
        ("'student' in meta", 1),
        ("not(", 2),
        (" or ", 4),
        (" and ", 10),
        // Macros with arguments, one called inside a `+` expression.
        ("macro banner(label, width)", 1),
        ("macro grade(points, outof)", 1),
        ("banner(heading | trim, 4) + banner(", 1),
        ("+ grade(card.total, card.rows * 40)", 1),
        // `if` / `elif` chains and nesting.
        ("{%- elif points", 4),
        ("{%- elif", 7),
        ("{%- if 'student' in meta", 1),
        // Loop variables, errors, generation, the prompt switch.
        ("loop.first", 2),
        ("loop.last", 3),
        ("loop.index0", 7),
        ("raise_exception(", 3),
        ("{% generation %}", 1),
        ("{% endgeneration %}", 1),
        ("add_generation_prompt", 2),
        // Both quote styles, bracket-string subscripts, spaceless filters,
        // expression indexes, reassigned variables, tags without dashes,
        // several tags on one line, the special tokens.
        ("\"TALLY chars=\"", 1),
        ("\"\\n\"", 2),
        ("m['role']", 1),
        ("m['content']", 1),
        ("|length", 2),
        ("[loop.index0 + 1]", 1),
        ("cap=40 * 2", 1),
        ("{% set shown =", 2),
        ("{{ bos_token }}", 1),
        ("{% if loop.last %}{{ eos_token }}{% endif %}", 1),
        ("bos_token", 1),
        ("eos_token", 1),
        // A nested test of both kinds.
        (" is not string", 1),
        ("m.content is mapping or m.content is iterable", 1),
        ("\\\\n'", 17),
    ];
    for (part, expected) in counts {
        assert_eq!(all.matches(part).count(), *expected, "{part}");
    }
    // A single backslash-n escape next to the doubled one.
    let doubled = all.matches(r"\\n").count();
    assert_eq!(all.matches(r"\n").count() - doubled, 3, "single escapes");
    // The scan reads the generation block as an `if` (step 1).
    let scanned = super::scan(GENERATION).unwrap();
    assert_eq!(scanned.text.matches("{% if true %}").count(), 1);
    assert_eq!(scanned.text.matches("{% endif %}").count(), 2);
    assert!(!scanned.text.contains("generation %}"));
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
