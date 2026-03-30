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

fn split_whitespace_quoted(buf: &[u8]) -> Vec<Vec<u8>> {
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
