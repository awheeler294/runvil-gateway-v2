//! Route patterns: literal segments, `{name}` segments and a final
//! `{*rest}`, how a path matches one, and whether two can match the same
//! path.

/// One segment of a pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Segment {
    /// Exactly this text, letter case counting.
    Literal(&'static str),
    /// Any one segment that is not empty, kept under this name.
    Named(&'static str),
    /// The rest of the path, one character or more, `/` included, kept
    /// under this name. Only last.
    Rest(&'static str),
}

/// The segments of `pattern`, which starts with `/`; else why it is not a
/// pattern.
pub(super) fn parse(pattern: &'static str) -> Result<Vec<Segment>, String> {
    match pattern.strip_prefix('/') {
        Some(after) => parse_after(after, pattern),
        None => Err(format!("the pattern `{pattern}` does not start with `/`")),
    }
}

/// The segments of `after`, a pattern without its first `/`; the pattern
/// is called `pattern` in a problem.
pub(super) fn parse_after(after: &'static str, pattern: &str) -> Result<Vec<Segment>, String> {
    let pieces: Vec<&'static str> = after.split('/').collect();
    let last = pieces.len() - 1;
    let mut segments = Vec::with_capacity(pieces.len());
    for (at, piece) in pieces.into_iter().enumerate() {
        let segment = match piece.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
            Some(inner) => match inner.strip_prefix('*') {
                Some(_) if at != last => {
                    return Err(format!(
                        "the pattern `{pattern}` has a `{{*…}}` segment that is not last"
                    ));
                }
                Some(name) if is_name(name) => Segment::Rest(name),
                None if is_name(inner) => Segment::Named(inner),
                _ => return Err(format!("the pattern `{pattern}` has a bad name")),
            },
            None if piece.contains(['{', '}']) => {
                return Err(format!(
                    "the pattern `{pattern}` has `{{` or `}}` inside a segment"
                ));
            }
            None => Segment::Literal(piece),
        };
        segments.push(segment);
    }
    let mut names: Vec<&str> = segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Named(name) | Segment::Rest(name) => Some(*name),
            Segment::Literal(_) => None,
        })
        .collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    if names.len() != count {
        return Err(format!("the pattern `{pattern}` uses a name twice"));
    }
    Ok(segments)
}

/// Whether `name` is a parameter name: letters, digits and `_`, not empty.
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// The named pieces of `path` when it matches `segments`, in order; else
/// `None`. `path` starts with `/`.
pub(super) fn matches(segments: &[Segment], path: &str) -> Option<Vec<(&'static str, String)>> {
    let mut rest = path.strip_prefix('/')?;
    let mut found = Vec::new();
    for (at, segment) in segments.iter().enumerate() {
        if let Segment::Rest(name) = segment {
            if rest.is_empty() {
                return None;
            }
            found.push((*name, rest.to_owned()));
            return Some(found);
        }
        let (piece, after) = match (rest.split_once('/'), at + 1 < segments.len()) {
            (Some((piece, after)), true) => (piece, after),
            (None, false) => (rest, ""),
            _ => return None,
        };
        match segment {
            Segment::Literal(text) if *text == piece => {}
            Segment::Named(name) if !piece.is_empty() => found.push((*name, piece.to_owned())),
            _ => return None,
        }
        rest = after;
    }
    Some(found)
}

/// Whether some path matches both `a` and `b`.
pub(super) fn overlap(a: &[Segment], b: &[Segment]) -> bool {
    match (a.split_first(), b.split_first()) {
        (None, None) => true,
        (Some((Segment::Rest(_), _)), _) => takes_rest(b),
        (_, Some((Segment::Rest(_), _))) => takes_rest(a),
        (Some((first_a, rest_a)), Some((first_b, rest_b))) => {
            let same = match (first_a, first_b) {
                (Segment::Literal(x), Segment::Literal(y)) => x == y,
                (Segment::Literal(text), Segment::Named(_))
                | (Segment::Named(_), Segment::Literal(text)) => !text.is_empty(),
                _ => true,
            };
            same && overlap(rest_a, rest_b)
        }
        _ => false,
    }
}

/// Whether the segments left of one pattern, where the other has its
/// `{*rest}`, can match one character or more.
fn takes_rest(left: &[Segment]) -> bool {
    !left.is_empty() && left != [Segment::Literal("")]
}
