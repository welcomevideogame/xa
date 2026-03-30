use std::io::{self, Read};

/// Reads all of stdin and splits it into items on `delimiter`.
/// Items are raw byte sequences; the delimiter itself is not included.
/// Trailing empty items (e.g. a trailing delimiter) are dropped.
pub fn read_items(delimiter: u8) -> io::Result<Vec<Vec<u8>>> {
    let mut buf = Vec::new();
    io::stdin().lock().read_to_end(&mut buf)?;

    if buf.is_empty() {
        return Ok(Vec::new());
    }

    let items: Vec<Vec<u8>> = buf
        .split(|&b| b == delimiter)
        .filter(|s| !s.is_empty())
        .map(<[u8]>::to_vec)
        .collect();

    Ok(items)
}

/// Reads all of stdin and splits it on whitespace, respecting `'` and `"` quoting.
/// This mirrors legacy xargs behaviour.
pub fn read_items_whitespace() -> io::Result<Vec<Vec<u8>>> {
    let mut buf = Vec::new();
    io::stdin().lock().read_to_end(&mut buf)?;
    Ok(split_whitespace_quoted(&buf))
}

pub(crate) fn split_whitespace_quoted(buf: &[u8]) -> Vec<Vec<u8>> {
    let mut items: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut in_single = false;
    let mut in_double = false;

    for &b in buf {
        if in_single {
            if b == b'\'' {
                in_single = false;
            } else {
                current.push(b);
            }
        } else if in_double {
            if b == b'"' {
                in_double = false;
            } else {
                current.push(b);
            }
        } else if b == b'\'' {
            in_single = true;
        } else if b == b'"' {
            in_double = true;
        } else if b.is_ascii_whitespace() {
            if !current.is_empty() {
                items.push(current.clone());
                current.clear();
            }
        } else {
            current.push(b);
        }
    }

    if !current.is_empty() {
        items.push(current);
    }

    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(input: &[u8]) -> Vec<String> {
        split_whitespace_quoted(input)
            .into_iter()
            .map(|b| String::from_utf8(b).unwrap())
            .collect()
    }

    #[test]
    fn empty_input() {
        assert_eq!(ws(b""), Vec::<String>::new());
    }

    #[test]
    fn only_whitespace() {
        assert_eq!(ws(b"   \t\n  "), Vec::<String>::new());
    }

    #[test]
    fn basic_split() {
        assert_eq!(ws(b"foo bar baz"), ["foo", "bar", "baz"]);
    }

    #[test]
    fn single_quotes_preserve_spaces() {
        assert_eq!(ws(b"'hello world' bye"), ["hello world", "bye"]);
    }

    #[test]
    fn double_quotes_preserve_spaces() {
        assert_eq!(ws(b"\"hello world\" bye"), ["hello world", "bye"]);
    }

    #[test]
    fn adjacent_quoted_tokens_merge() {
        // 'foo''bar' → foobar (two adjacent quoted tokens form one item)
        assert_eq!(ws(b"'foo''bar'"), ["foobar"]);
    }

    #[test]
    fn unclosed_single_quote_uses_rest() {
        // Unclosed quote: rest of input is the item
        assert_eq!(ws(b"'hello"), ["hello"]);
    }

    #[test]
    fn unclosed_double_quote_uses_rest() {
        assert_eq!(ws(b"\"hello"), ["hello"]);
    }

    #[test]
    fn tabs_and_newlines_as_delimiters() {
        assert_eq!(ws(b"a\tb\nc"), ["a", "b", "c"]);
    }

    #[test]
    fn empty_single_quotes_are_dropped() {
        // Empty quoted tokens produce no item — same as xargs.
        assert_eq!(ws(b"'' b"), ["b"]);
    }
}
