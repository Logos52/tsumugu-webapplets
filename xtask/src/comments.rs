use std::fs;
use std::path::{Path, PathBuf};

pub fn no_comments(root: &Path) -> Result<(), String> {
    let mut hits = Vec::new();
    for path in rust_files(root)? {
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for (line, comment) in forbidden_comments(&text) {
            hits.push(format!("{}:{line}: {comment}", path.strip_prefix(root).unwrap_or(&path).display()));
        }
    }
    if hits.is_empty() {
        println!("no comments without a URL in .rs files");
        Ok(())
    } else {
        Err(format!("comments without an http:// or https:// URL:\n{}", hits.join("\n")))
    }
}

fn rust_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name.starts_with('.') || name.starts_with("target") || name == "dist" {
                    continue;
                }
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

pub fn forbidden_comments(src: &str) -> Vec<(usize, String)> {
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut line = 1;
    let mut hits = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                let start = i;
                let start_line = line;
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                let comment = &src[start..i];
                if !keeps_url(comment) {
                    hits.push((start_line, comment.trim().to_string()));
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let start = i;
                let start_line = line;
                i += 2;
                let mut depth = 1;
                while i < bytes.len() && depth > 0 {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                        depth += 1;
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                        depth -= 1;
                        i += 2;
                        continue;
                    }
                    i += 1;
                }
                let comment = &src[start..i.min(src.len())];
                if !keeps_url(comment) {
                    hits.push((start_line, comment.lines().next().unwrap_or(comment).trim().to_string()));
                }
            }
            b'r' | b'b' | b'c' if raw_or_byte_string_ahead(bytes, i) => {
                i = skip_raw_or_byte_string(bytes, i, &mut line);
            }
            b'"' => {
                i = skip_string(bytes, i + 1, &mut line);
            }
            b'\'' => {
                i = skip_char_or_lifetime(bytes, i, &mut line);
            }
            _ => i += 1,
        }
    }
    hits
}

fn keeps_url(comment: &str) -> bool {
    comment.contains("http://") || comment.contains("https://")
}

fn raw_or_byte_string_ahead(bytes: &[u8], i: usize) -> bool {
    let rest = &bytes[i..];
    rest.starts_with(b"r\"")
        || rest.starts_with(b"r#")
        || rest.starts_with(b"br\"")
        || rest.starts_with(b"br#")
        || rest.starts_with(b"cr\"")
        || rest.starts_with(b"cr#")
        || rest.starts_with(b"b\"")
        || rest.starts_with(b"c\"")
}

fn skip_raw_or_byte_string(bytes: &[u8], mut i: usize, line: &mut usize) -> usize {
    if bytes[i] == b'b' || bytes[i] == b'c' {
        if bytes.get(i + 1) == Some(&b'"') {
            return skip_string(bytes, i + 2, line);
        }
        i += 1;
    }
    if bytes.get(i) != Some(&b'r') {
        return i + 1;
    }
    i += 1;
    let mut hashes = 0;
    while bytes.get(i) == Some(&b'#') {
        hashes += 1;
        i += 1;
    }
    if bytes.get(i) != Some(&b'"') {
        return i;
    }
    i += 1;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            *line += 1;
        }
        if bytes[i] == b'"' && bytes[i + 1..].iter().take(hashes).filter(|b| **b == b'#').count() == hashes {
            return i + 1 + hashes;
        }
        i += 1;
    }
    i
}

fn skip_string(bytes: &[u8], mut i: usize, line: &mut usize) -> usize {
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => {
                *line += 1;
                i += 1;
            }
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

fn skip_char_or_lifetime(bytes: &[u8], i: usize, line: &mut usize) -> usize {
    if bytes.get(i + 1) == Some(&b'\\') {
        let mut j = i + 2;
        while j < bytes.len() && bytes[j] != b'\'' && bytes[j] != b'\n' {
            j += 1;
        }
        return if bytes.get(j) == Some(&b'\'') { j + 1 } else { i + 1 };
    }
    if bytes.get(i + 2) == Some(&b'\'') {
        if bytes[i + 1] == b'\n' {
            *line += 1;
        }
        return i + 3;
    }
    i + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_in_strings_are_not_comments() {
        let src = "let u = \"https://example.com\";\nlet v = \"// not a comment\";\n";
        assert!(forbidden_comments(src).is_empty());
    }

    #[test]
    fn a_plain_comment_is_refused() {
        let hits = forbidden_comments("fn f() {} // explain\n");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, 1);
    }

    #[test]
    fn a_url_comment_is_kept() {
        let src = "//! source <https://example.com/spec>\nfn f() {}\n";
        assert!(forbidden_comments(src).is_empty());
    }

    #[test]
    fn attributes_are_not_comments() {
        let src = "#![forbid(unsafe_code)]\n#[test]\nfn f() {}\n";
        assert!(forbidden_comments(src).is_empty());
    }

    #[test]
    fn a_block_comment_without_a_url_is_refused() {
        let hits = forbidden_comments("/* hide */\nfn f() {}\n");
        assert_eq!(hits.len(), 1);
    }
}
