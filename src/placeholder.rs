use std::ffi::OsString;
#[cfg(unix)]
use std::os::unix::ffi::OsStringExt;

/// Convert raw bytes to an `OsString`.
///
/// On Unix, the bytes are used directly (no UTF-8 requirement).
/// On other platforms, bytes are interpreted as UTF-8 with lossy conversion.
fn bytes_to_osstring(bytes: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        OsString::from_vec(bytes.to_vec())
    }
    #[cfg(not(unix))]
    {
        OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// Expand all placeholder tokens in `argv` for a batch of `items`.
///
/// The command name (argv[0]) is expanded with the first item.
/// If placeholders are present, argv[1..] is expanded once per item and
/// the results are concatenated — giving one command invocation covering
/// the whole batch.
/// If no placeholders are present, all items are appended as trailing args.
pub fn expand_batch(
    argv: &[String],
    items: &[Vec<u8>],
    batch_index: usize,
    slot: usize,
) -> Vec<OsString> {
    if items.is_empty() {
        return argv.iter().map(OsString::from).collect();
    }

    let has_placeholder = argv.iter().any(|a| contains_placeholder(a));

    if has_placeholder {
        // Expand full argv for the first item (includes the command name).
        let mut result: Vec<OsString> = argv
            .iter()
            .map(|arg| expand_arg(arg, &items[0], batch_index, slot))
            .collect();
        // For remaining items, expand argv[1..] and append.
        for item in &items[1..] {
            for arg in argv.get(1..).unwrap_or_default() {
                result.push(expand_arg(arg, item, batch_index, slot));
            }
        }
        result
    } else {
        let mut result: Vec<OsString> = argv.iter().map(OsString::from).collect();
        for item in items {
            result.push(bytes_to_osstring(item));
        }
        result
    }
}

fn contains_placeholder(s: &str) -> bool {
    s.contains("{}")
        || s.contains("{/}")
        || s.contains("{.}")
        || s.contains("{/.}")
        || s.contains("{ext}")
        || s.contains("{#}")
        || s.contains("{slot}")
}

fn expand_arg(arg: &str, item: &[u8], index: usize, slot: usize) -> OsString {
    // Fast path: no placeholder at all.
    if !contains_placeholder(arg) {
        return OsString::from(arg);
    }

    // Replace in priority order: longest tokens first to avoid partial matches.
    // {/.} must be checked before {/} and {.}.
    let mut s = arg.to_string();

    if s.contains("{/.}") {
        let replacement = basename_no_ext(item);
        s = replace_bytes_placeholder(&s, "{/.}", &replacement);
    }
    if s.contains("{/}") {
        let replacement = basename(item);
        s = replace_bytes_placeholder(&s, "{/}", &replacement);
    }
    if s.contains("{.}") {
        let replacement = no_ext(item);
        s = replace_bytes_placeholder(&s, "{.}", &replacement);
    }
    if s.contains("{ext}") {
        let replacement = ext(item);
        s = replace_bytes_placeholder(&s, "{ext}", &replacement);
    }
    if s.contains("{}") {
        let replacement = item.to_vec();
        s = replace_bytes_placeholder(&s, "{}", &replacement);
    }
    if s.contains("{#}") {
        s = s.replace("{#}", &index.to_string());
    }
    if s.contains("{slot}") {
        s = s.replace("{slot}", &slot.to_string());
    }

    OsString::from(s)
}

/// Replace all occurrences of `token` (a plain ASCII string) in `s` with `bytes`.
/// Returns a lossy UTF-8 string — correct for ASCII paths, approximate for non-UTF-8.
/// The caller converts to `OsString` afterward.
///
/// For paths that are valid UTF-8 this is lossless. For non-UTF-8 paths the
/// expanded argument will contain the UTF-8 replacement character, which is a
/// known limitation of mixing string templates with raw-byte items.
fn replace_bytes_placeholder(s: &str, token: &str, bytes: &[u8]) -> String {
    // Try to interpret bytes as UTF-8; fall back to lossy conversion.
    let replacement = String::from_utf8_lossy(bytes);
    s.replace(token, &replacement)
}

/// Returns the basename of a byte-path (everything after the last '/').
fn basename(item: &[u8]) -> Vec<u8> {
    item.rsplit(|&b| b == b'/').next().unwrap_or(item).to_vec()
}

/// Returns the item with its extension stripped.
/// Extension = last '.'-separated component of the basename, if any.
/// If there is no extension (or the basename starts with '.'), returns item unchanged.
fn no_ext(item: &[u8]) -> Vec<u8> {
    // Find the last '/' to locate the basename within the full path.
    let (dir, base) = match item.iter().rposition(|&b| b == b'/') {
        Some(i) => (&item[..=i], &item[i + 1..]),
        None => (&b""[..], item),
    };

    match strip_ext(base) {
        Some(stem) => {
            let mut result = dir.to_vec();
            result.extend_from_slice(stem);
            result
        }
        None => item.to_vec(),
    }
}

/// Returns the basename with its extension stripped.
fn basename_no_ext(item: &[u8]) -> Vec<u8> {
    let base = basename(item);
    strip_ext(&base).unwrap_or(&base).to_vec()
}

/// Returns the extension of the item (e.g. `photo.png` → `png`).
/// Returns an empty vec if the basename has no strippable extension.
fn ext(item: &[u8]) -> Vec<u8> {
    let base = basename(item);
    let start = usize::from(base.starts_with(b"."));
    match base[start..].iter().rposition(|&b| b == b'.') {
        Some(rel) => base[start + rel + 1..].to_vec(),
        None => Vec::new(),
    }
}

/// Strips the extension from a basename byte slice.
/// Returns `None` if there is no strippable extension.
fn strip_ext(base: &[u8]) -> Option<&[u8]> {
    // A leading dot (hidden file) is not treated as an extension separator.
    let start = usize::from(base.starts_with(b"."));
    match base[start..].iter().rposition(|&b| b == b'.') {
        Some(rel) => Some(&base[..start + rel]),
        None => None,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn s(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    // Single-item convenience for the unit tests below.
    fn expand(argv: &[String], item: &[u8], index: usize, slot: usize) -> Vec<OsString> {
        expand_batch(argv, &[item.to_vec()], index, slot)
    }

    #[test]
    fn test_basename() {
        assert_eq!(s(&basename(b"/home/user/photo.png")), "photo.png");
        assert_eq!(s(&basename(b"photo.png")), "photo.png");
        assert_eq!(s(&basename(b"/foo/bar/")), "");
    }

    #[test]
    fn test_no_ext() {
        assert_eq!(s(&no_ext(b"/home/user/photo.png")), "/home/user/photo");
        assert_eq!(s(&no_ext(b"photo.png")), "photo");
        assert_eq!(s(&no_ext(b"photo")), "photo");
        assert_eq!(s(&no_ext(b".hidden")), ".hidden");
        assert_eq!(s(&no_ext(b".hidden.txt")), ".hidden");
    }

    #[test]
    fn test_basename_no_ext() {
        assert_eq!(s(&basename_no_ext(b"/home/user/photo.png")), "photo");
        assert_eq!(s(&basename_no_ext(b"photo.png")), "photo");
        assert_eq!(s(&basename_no_ext(b".hidden")), ".hidden");
    }

    #[test]
    fn no_placeholder_appends() {
        let argv = vec!["rm".to_string(), "-f".to_string()];
        let result = expand(&argv, b"/tmp/file.txt", 1, 0);
        assert_eq!(
            result,
            vec![
                OsString::from("rm"),
                OsString::from("-f"),
                OsString::from("/tmp/file.txt"),
            ]
        );
    }

    #[test]
    fn bare_placeholder() {
        let argv = vec!["echo".to_string(), "{}".to_string()];
        let result = expand(&argv, b"hello world", 1, 0);
        assert_eq!(
            result,
            vec![OsString::from("echo"), OsString::from("hello world")]
        );
    }

    #[test]
    fn slash_placeholder() {
        let argv = vec!["echo".to_string(), "{/}".to_string()];
        let result = expand(&argv, b"/home/user/photo.png", 1, 0);
        assert_eq!(
            result,
            vec![OsString::from("echo"), OsString::from("photo.png")]
        );
    }

    #[test]
    fn dot_placeholder() {
        let argv = vec![
            "cwebp".to_string(),
            "{}".to_string(),
            "-o".to_string(),
            "{.}.webp".to_string(),
        ];
        let result = expand(&argv, b"assets/hero.png", 1, 0);
        assert_eq!(
            result,
            vec![
                OsString::from("cwebp"),
                OsString::from("assets/hero.png"),
                OsString::from("-o"),
                OsString::from("assets/hero.webp"),
            ]
        );
    }

    #[test]
    fn slashdot_placeholder() {
        let argv = vec!["echo".to_string(), "{/.}".to_string()];
        let result = expand(&argv, b"/home/user/photo.png", 1, 0);
        assert_eq!(
            result,
            vec![OsString::from("echo"), OsString::from("photo")]
        );
    }

    #[test]
    fn index_placeholder() {
        let argv = vec!["echo".to_string(), "{#}".to_string()];
        let result = expand(&argv, b"file.txt", 3, 0);
        assert_eq!(result, vec![OsString::from("echo"), OsString::from("3")]);
    }

    #[test]
    fn slot_placeholder() {
        let argv = vec!["echo".to_string(), "{slot}".to_string()];
        let result = expand(&argv, b"file.txt", 1, 2);
        assert_eq!(result, vec![OsString::from("echo"), OsString::from("2")]);
    }
}
