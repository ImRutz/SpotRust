//! Regex replacement over raw file text, with the replacement-template syntax
//! that SpotX's patch definitions use (`$1`, `$&`, `$$`).
//!
//! The patterns in `data/patches.json` were written against the raw,
//! minified JavaScript of `xpui.spa`, so matching happens on raw text.

use fancy_regex::Captures;

/// Expands a replacement template (`$1`..`$9`, `$&` = whole match, `$$` = `$`,
/// `\1`..`\9` as an alias for `$1`..`$9`) with the captures of a match.
pub fn expand_template<'t>(
    tpl: &str,
    caps: &Captures<'t, str>,
) -> std::result::Result<String, String> {
    let bytes = tpl.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if (b == b'\\' || b == b'$') && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let d = (bytes[i + 1] - b'0') as usize;
            i += 2;
            if let Some(c) = caps.get(d) {
                out.push_str(c.as_str());
            }
            continue;
        }
        if b == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
            out.push('$');
            i += 2;
            continue;
        }
        if b == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'&' {
            // `$&` is the whole match, as in .NET regex replacements.
            if let Some(c) = caps.get(0) {
                out.push_str(c.as_str());
            }
            i += 2;
            continue;
        }
        if b == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
            out.push('\\');
            i += 2;
            continue;
        }
        let ch = tpl[i..].chars().next().expect("non-empty");
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

/// Backtracking budget for one regex match attempt. The default of fancy-regex
/// (one million steps) is too low for look-around patterns running on the
/// 8+ MB minified `xpui.js`.
const BACKTRACK_LIMIT: usize = 50_000_000;

/// Compiles a fancy-regex (supports look-around and backreferences).
pub fn compile(pattern: &str) -> std::result::Result<fancy_regex::Regex, String> {
    let mut builder = fancy_regex::RegexBuilder::new(pattern);
    builder.backtrack_limit(BACKTRACK_LIMIT);
    builder.build().map_err(|e| format!("{e}"))
}

/// Replaces every match of `pattern` in `source` with `replacement` (a
/// `$1`-style template). `max_matches == 0` means all matches. Returns the
/// edited text and the number of replacements made.
pub fn replace_all(
    source: &str,
    pattern: &str,
    replacement: &str,
    max_matches: usize,
) -> std::result::Result<(String, usize), String> {
    let re = compile(pattern)?;
    let mut out = String::with_capacity(source.len());
    let mut count = 0usize;
    let mut pos = 0usize;
    while let Some(caps) = re
        .captures(&source[pos..])
        .map_err(|e| format!("regex error: {e}"))?
    {
        let m = caps.get(0).expect("group 0 always exists");
        let (ms, me) = (pos + m.start(), pos + m.end());
        out.push_str(&source[pos..ms]);
        out.push_str(&expand_template(replacement, &caps)?);
        count += 1;
        if max_matches > 0 && count >= max_matches {
            pos = me;
            break;
        }
        if me == ms {
            // Zero-width match: copy one character and continue after it so the
            // loop always advances.
            match source[me..].chars().next() {
                Some(ch) => {
                    out.push(ch);
                    pos = me + ch.len_utf8();
                }
                None => {
                    pos = me;
                    break;
                }
            }
        } else {
            pos = me;
        }
    }
    out.push_str(&source[pos..]);
    if count == 0 {
        return Ok((source.to_string(), 0));
    }
    Ok((out, count))
}

/// Counts matches of `pattern` in `source`.
pub fn count_matches(source: &str, pattern: &str) -> std::result::Result<usize, String> {
    let re = compile(pattern)?;
    let mut count = 0usize;
    let mut pos = 0usize;
    while pos <= source.len()
        && let Some(caps) = re
            .captures(&source[pos..])
            .map_err(|e| format!("regex error: {e}"))?
    {
        let m = caps.get(0).expect("group 0 always exists");
        count += 1;
        let next = if m.end() == 0 {
            m.start()
                + source[pos + m.start()..]
                    .chars()
                    .next()
                    .map(|c| c.len_utf8())
                    .unwrap_or(1)
        } else {
            m.end()
        };
        pos += next;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(tpl: &str, pat: &str, text: &str) -> String {
        let re = compile(pat).unwrap();
        let caps = re.captures(text).unwrap().unwrap();
        expand_template(tpl, &caps).unwrap()
    }

    #[test]
    fn template_expands_numbered_and_special_groups() {
        assert_eq!(expand("[$1|$2]", r"(\w+)-(\w+)", "foo-bar"), "[foo|bar]");
        assert_eq!(expand("<$&>", r"\d+", "a123b"), "<123>");
        assert_eq!(expand("$$1", r"x", "x"), "$1");
        assert_eq!(expand(r"\1-\2", r"(\w)(\w)", "ab"), "a-b");
        assert_eq!(expand("$1total", r"(\w+)", "sum"), "sumtotal");
        assert_eq!(expand("$9", r"(\w+)", "sum"), "");
        assert_eq!(expand("plain ünïcode $", r"x", "x"), "plain ünïcode $");
    }

    #[test]
    fn replace_all_handles_zero_width_matches_without_looping() {
        let (out, n) = replace_all("ab", "", "-", 0).unwrap();
        assert_eq!((out.as_str(), n), ("-a-b-", 3));
        // "a*" matches the whole run once, then the empty match at the end.
        let (out, n) = replace_all("aaa", "a*", "x", 0).unwrap();
        assert_eq!((out.as_str(), n), ("xx", 2));
    }

    #[test]
    fn replace_all_respects_max_matches_and_no_match() {
        let (out, n) = replace_all("a a a", "a", "b", 2).unwrap();
        assert_eq!((out.as_str(), n), ("b b a", 2));
        let (out, n) = replace_all("abc", "z", "y", 0).unwrap();
        assert_eq!((out.as_str(), n), ("abc", 0));
    }

    #[test]
    fn count_matches_counts_overlapping_candidates() {
        assert_eq!(count_matches("a1b22c333", r"\d+").unwrap(), 3);
        assert_eq!(count_matches("xyz", r"\d").unwrap(), 0);
    }

    #[test]
    fn invalid_pattern_is_an_error() {
        assert!(compile("(").is_err());
    }
}
