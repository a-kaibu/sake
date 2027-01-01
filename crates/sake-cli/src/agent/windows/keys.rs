//! キーの組の、Windows の仮想キーと走査コードの上げ下げ (US 配列)。

use sake::host::{Scan, Vk};
use sake_scene::keys::{Chord, Named, Plain, Tapped};

/// 英字の走査コード (`a` から `z` の順)。
const LETTERS: [u8; 26] = [
    0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
];

/// 数字の走査コード (`0` から `9` の順)。
const DIGITS: [u8; 10] = [0x0B, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A];

/// 一つのキー。
type Key = (Vk, Scan);

const fn plain_scan(code: u8) -> Scan {
    Scan { code, extended: false }
}

/// 主のキーの側ではなく拡張のキー (矢印など)。
const fn extended(code: u8) -> Scan {
    Scan { code, extended: true }
}

const SHIFT: Key = (Vk(0x10), plain_scan(0x2A));
const CONTROL: Key = (Vk(0x11), plain_scan(0x1D));

const fn named(key: Named) -> Key {
    match key {
        Named::Enter => (Vk(0x0D), plain_scan(0x1C)),
        Named::Tab => (Vk(0x09), plain_scan(0x0F)),
        Named::Escape => (Vk(0x1B), plain_scan(0x01)),
        Named::Backspace => (Vk(0x08), plain_scan(0x0E)),
        Named::Delete => (Vk(0x2E), extended(0x53)),
        Named::Up => (Vk(0x26), extended(0x48)),
        Named::Down => (Vk(0x28), extended(0x50)),
        Named::Left => (Vk(0x25), extended(0x4B)),
        Named::Right => (Vk(0x27), extended(0x4D)),
        Named::Home => (Vk(0x24), extended(0x47)),
        Named::End => (Vk(0x23), extended(0x4F)),
        Named::PageUp => (Vk(0x21), extended(0x49)),
        Named::PageDown => (Vk(0x22), extended(0x51)),
    }
}

/// 英小文字か数字のキー。仮想キーは大文字か数字の ASCII。
fn plain(key: Plain) -> Option<Key> {
    let letter = key.letter();
    let (first, scans): (u8, &[u8]) = if letter.is_ascii_digit() { (b'0', &DIGITS) } else { (b'a', &LETTERS) };
    let code = *scans.get(usize::from(letter.checked_sub(first)?))?;
    Some((Vk(letter.to_ascii_uppercase()), plain_scan(code)))
}

/// `chord` を打つ上げ下げ (仮想キー・走査コード・押したか) の列。
///
/// # Errors
///
/// Alt の組。
pub(super) fn strokes(chord: Chord) -> Result<Vec<(Vk, Scan, bool)>, String> {
    if chord.held.alt {
        return Err("Windows の画面では Alt の組を打てない".to_owned());
    }
    let key = match chord.key {
        Tapped::Named(key) => named(key),
        Tapped::Plain(key) => plain(key).ok_or_else(|| format!("打てないキー: {chord:?}"))?,
    };
    let held: Vec<Key> = [(chord.held.shift, SHIFT), (chord.held.control, CONTROL)].into_iter().filter_map(|(held, key)| held.then_some(key)).collect();
    let pressed = held.iter().chain([&key]).map(|&(vk, scan)| (vk, scan, true));
    let released = std::iter::once(&key).chain(held.iter().rev()).map(|&(vk, scan)| (vk, scan, false));
    Ok(pressed.chain(released).collect())
}

#[cfg(test)]
mod tests;
