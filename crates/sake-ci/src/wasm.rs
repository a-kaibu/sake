//! Wasm のバイト列の節。

/// `bytes` の頭の LEB128 の数と、残り。
fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0_usize;
    for (at, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7F).checked_shl(u32::try_from(at).ok()?.checked_mul(7)?)?;
        if byte & 0x80 == 0 {
            return Some((value, bytes.get(at.checked_add(1)?..)?));
        }
    }
    None
}

/// 節の並びを読んで、custom の節の名前を集める。
fn named(mut rest: &[u8]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    while let Some((kind, after)) = rest.split_first() {
        let (size, after) = number(after)?;
        let (body, after) = after.split_at_checked(size)?;
        if *kind == 0 {
            let (length, name) = number(body)?;
            found.push(String::from_utf8(name.get(..length)?.to_vec()).ok()?);
        }
        rest = after;
    }
    Some(found)
}

/// Wasm の module `bytes` の custom の節の名前。
///
/// # Errors
///
/// Wasm の module でない。
pub fn custom_sections(bytes: &[u8]) -> Result<Vec<String>, String> {
    bytes.strip_prefix(b"\0asm\x01\0\0\0").and_then(named).ok_or_else(|| "Wasm の module でない".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_custom_sections_are_named() {
        let long = [&[0, 0x82, 0x01, 4][..], b"name", &[0; 125]].concat();
        let module = [&b"\0asm\x01\0\0\0"[..], &[1, 1, 0], &long, &[0, 2, 1, b'x']].concat();
        assert_eq!(custom_sections(&module), Ok(vec!["name".to_owned(), "x".to_owned()]));
        assert!(custom_sections(&module[..20]).is_err());
        assert!(custom_sections(b"MZ").is_err());
    }
}
