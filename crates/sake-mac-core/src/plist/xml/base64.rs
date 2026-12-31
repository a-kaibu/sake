//! `<data>` の Base64 (RFC 4648)。空白は読み飛ばす。

use super::Broken;

fn digit(byte: u8) -> Result<u32, Broken> {
    let value = match byte {
        b'A'..=b'Z' => byte.wrapping_sub(b'A'),
        b'a'..=b'z' => byte.wrapping_sub(b'a').wrapping_add(26),
        b'0'..=b'9' => byte.wrapping_sub(b'0').wrapping_add(52),
        b'+' => 62,
        b'/' => 63,
        _ => return Err(Broken::Shape),
    };
    Ok(u32::from(value))
}

pub(super) fn decode(text: &str) -> Result<Vec<u8>, Broken> {
    let bytes: Vec<u8> = text.bytes().filter(|byte| !byte.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return Err(Broken::Shape);
    }
    let mut out = Vec::new();
    let mut groups = bytes.chunks(4).peekable();
    while let Some(group) = groups.next() {
        let padding = group.iter().rev().take_while(|&&byte| byte == b'=').count();
        if padding > 2 || (padding > 0 && groups.peek().is_some()) {
            return Err(Broken::Shape);
        }
        let mut bits: u32 = 0;
        for (at, &byte) in group.iter().enumerate() {
            let value = if at.wrapping_add(padding) >= group.len() { 0 } else { digit(byte)? };
            bits = bits.wrapping_shl(6) | value;
        }
        let [_, first, second, third] = bits.to_be_bytes();
        let kept = 3usize.saturating_sub(padding);
        out.extend([first, second, third].into_iter().take(kept));
    }
    Ok(out)
}
