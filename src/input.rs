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
