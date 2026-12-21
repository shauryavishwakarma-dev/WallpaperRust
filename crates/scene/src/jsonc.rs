//! String-literal-aware JSONC sanitizer for Wallpaper Engine JSON files.
//!
//! Wallpaper Engine uses a relaxed `jsoncpp` parser that accepts UTF-8 BOMs,
//! `//` line comments, `/* ... */` block comments, and trailing commas before
//! `}` or `]`. Running every WE JSON document through [`sanitize_jsonc`] before
//! `serde_json::from_str` prevents valid community wallpapers from failing with
//! strict RFC 8259 syntax errors.

/// Strips UTF-8 BOM, `//` and `/* ... */` comments outside quoted strings, and
/// trailing commas immediately before `}` or `]`.
#[must_use]
pub fn sanitize_jsonc(input: &str) -> String {
    let src = input.trim_start_matches('\u{feff}');
    // Fast path: if there are no comment markers or commas followed by whitespace+closing,
    // still run our single O(n) pass — it only allocates once and avoids subtle edge cases.
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut no_comments = Vec::with_capacity(len);

    // Pass 1: strip `//` and `/* ... */` comments outside JSON string literals.
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    while i < len {
        let b = bytes[i];
        if in_str {
            no_comments.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            no_comments.push(b);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    if bytes[i] == b'\n' {
                        no_comments.push(b'\n');
                    }
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
        }
        no_comments.push(b);
        i += 1;
    }

    // Pass 2: remove trailing commas before `}` or `]` outside quoted strings.
    let mut out = Vec::with_capacity(no_comments.len());
    let nb = no_comments.as_slice();
    let nlen = nb.len();
    let mut j = 0usize;
    in_str = false;
    escaped = false;
    while j < nlen {
        let b = nb[j];
        if in_str {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push(b);
            j += 1;
            continue;
        }
        if b == b',' {
            // Look ahead past ASCII whitespace for `}` or `]`.
            let mut k = j + 1;
            while k < nlen && nb[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < nlen && (nb[k] == b'}' || nb[k] == b']') {
                // Skip this trailing comma.
                j += 1;
                continue;
            }
        }
        out.push(b);
        j += 1;
    }

    // Safety: `src` was valid UTF-8 and we only removed pure-ASCII tokens (`//`, `/*`, `*/`, `,`)
    // outside multi-byte UTF-8 sequences.
    String::from_utf8(out).unwrap_or_else(|_| src.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn strips_bom_comments_and_trailing_commas_preserving_strings() {
        let raw = "\u{feff}{\n  // line comment\n  \"url\": \"https://example.com/*not_comment*/\",\n  /* block\n     comment */\n  \"arr\": [1, 2, 3, ],\n  \"nested\": { \"a\": \"x, }\", },\n}";
        let clean = sanitize_jsonc(raw);
        let parsed: Value = serde_json::from_str(&clean).expect("sanitized JSONC must parse");
        assert_eq!(parsed["url"], "https://example.com/*not_comment*/");
        assert_eq!(parsed["arr"], serde_json::json!([1, 2, 3]));
        assert_eq!(parsed["nested"]["a"], "x, }");
    }
}
