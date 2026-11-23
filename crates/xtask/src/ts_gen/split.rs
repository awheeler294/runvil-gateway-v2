//! The named shapes' files: `api.ts`, and `api-2.ts`, `api-3.ts` and on when
//! the shapes are too long for one file (the 500-line limit). The shapes
//! fill the files in name order, each up to [`BUDGET`] lines; a file imports
//! from the others the names it uses, and `api.ts` exports every other file
//! and `operations.ts`, so the page imports from `api.ts` alone.

use std::fmt::Write as _;

use super::{HEADER, names_word};

/// The most lines of shapes in one file, leaving room for its header and
/// imports.
const BUDGET: usize = 440;

/// The files' names, in order.
const NAMES: [&str; 6] = [
    "api.ts", "api-2.ts", "api-3.ts", "api-4.ts", "api-5.ts", "api-6.ts",
];

/// The shapes `shapes` (each name with its text, in name order) in their
/// files. Why, when they need more files than [`NAMES`] has.
pub(super) fn files(shapes: &[(String, String)]) -> Result<super::Files, String> {
    let mut chunks: Vec<Vec<&(String, String)>> = vec![Vec::new()];
    let mut lines = 0;
    for shape in shapes {
        let count = shape.1.lines().count();
        if lines + count > BUDGET && chunks.last().is_some_and(|chunk| !chunk.is_empty()) {
            chunks.push(Vec::new());
            lines = 0;
        }
        lines += count;
        if let Some(chunk) = chunks.last_mut() {
            chunk.push(shape);
        }
    }
    if chunks.len() > NAMES.len() {
        return Err(format!(
            "the named shapes need {} files; the generator names only {}",
            chunks.len(),
            NAMES.len()
        ));
    }
    let mut files = Vec::new();
    for (index, chunk) in chunks.iter().enumerate() {
        let body: String = chunk.iter().map(|(_, text)| text.as_str()).collect();
        let mut text = String::from(HEADER);
        if index == 0 {
            text.push_str(
                "// The Gateway's answers and request bodies (E-2.1), as TypeScript types;\n\
                 // each operation's answer and body are in operations.ts, exported from here too.\n",
            );
        } else {
            text.push_str(
                "// More of the Gateway's named shapes (E-2.1), split from api.ts for the\n\
                 // 500-line limit and exported from there.\n",
            );
        }
        let mut imports = String::new();
        for (other, names) in chunks
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
        {
            let used: Vec<&str> = names
                .iter()
                .map(|(name, _)| name.as_str())
                .filter(|name| names_word(&body, name))
                .collect();
            if !used.is_empty() {
                writeln!(
                    imports,
                    "import type {{ {} }} from \"./{}\";",
                    used.join(", "),
                    NAMES[other]
                )
                .map_err(|error| error.to_string())?;
            }
        }
        if !imports.is_empty() {
            text.push('\n');
            text.push_str(&imports);
        }
        text.push_str(&body);
        if index == 0 {
            text.push('\n');
            for name in NAMES.iter().take(chunks.len()).skip(1) {
                writeln!(text, "export * from \"./{name}\";").map_err(|error| error.to_string())?;
            }
            text.push_str("export * from \"./operations.ts\";\n");
        }
        files.push((NAMES[index], text));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{BUDGET, files};

    /// A shape `name` of `lines` lines that names `uses`.
    fn shape(name: &str, lines: usize, uses: &str) -> (String, String) {
        let mut text = format!("\nexport interface {name} {{\n  a: {uses};\n");
        for _ in 3..lines {
            text.push_str("  b: string;\n");
        }
        text.push_str("}\n");
        (name.to_owned(), text)
    }

    #[test]
    fn shapes_too_long_for_one_file_go_on_in_the_next_and_import_each_other() {
        let shapes = [
            shape("Alpha", BUDGET - 10, "Zeta"),
            shape("Beta", 20, "Alpha"),
            shape("Zeta", 5, "string"),
        ];
        let made = files(&shapes).unwrap();
        let names: Vec<&str> = made.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["api.ts", "api-2.ts"]);
        let (first, second) = (&made[0].1, &made[1].1);
        assert!(
            first.contains("import type { Zeta } from \"./api-2.ts\";\n"),
            "{first}"
        );
        assert!(first.contains("export interface Alpha"), "{first}");
        assert!(
            first
                .ends_with("\nexport * from \"./api-2.ts\";\nexport * from \"./operations.ts\";\n"),
            "{first}"
        );
        assert!(
            second.contains("import type { Alpha } from \"./api.ts\";\n"),
            "{second}"
        );
        assert!(
            second.contains("export interface Beta") && second.contains("export interface Zeta")
        );
        for (name, text) in &made {
            assert!(text.lines().count() < 500, "{name}");
        }
    }
}
