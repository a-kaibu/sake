//! 解読器を独立した解読器と突き合わせる試験の、命令のバイト列の並びと、食い違いの見せ方。32 ビットと 64 ビットの解読器が使う。

use std::collections::BTreeMap;

/// 命令の前に置ける接頭辞 (REX を除く)。
pub const LEGACY_PREFIXES: [u8; 11] = [0x26, 0x2E, 0x36, 0x3E, 0x64, 0x65, 0x66, 0x67, 0xF0, 0xF2, 0xF3];

/// 食い違いを、食い違い方 (バイト列を除いた部分) ごとに一つずつ見せる。
///
/// # Panics
///
/// 食い違いが一つでもあれば。
pub fn assert_agrees(found: &[String]) {
    let mut kinds = BTreeMap::new();
    for message in found {
        let kind = message.split_once("]: ").map_or(message.as_str(), |(_, rest)| rest);
        kinds.entry(kind.split(" (").next().unwrap_or(kind).to_owned()).or_insert(message.as_str());
    }
    let shown: Vec<&str> = kinds.values().take(40).copied().collect();
    assert!(found.is_empty(), "{} 件の食い違い ({} 通り):\n{}", found.len(), kinds.len(), shown.join("\n"));
}

/// 先頭 `head` の後を `tail` で埋めた 15 バイトの列。
#[must_use]
pub fn padded(head: &[u8], tail: u8) -> [u8; 15] {
    core::array::from_fn(|at| head.get(at).copied().unwrap_or(tail))
}

/// 先頭 2 バイトの全ての組み合わせに、ModRM・SIB・続きの代表を付け、全ての長さで切った列 (途中で終わる列の扱いも
/// 確かめる) を `mismatch` に渡し、食い違いを集める。
pub fn two_byte_starts(mut mismatch: impl FnMut(&[u8]) -> Option<String>) -> Vec<String> {
    let mut found = Vec::new();
    for tail in [0x00u8, 0xFF, 0x25] {
        for third in [0x00u8, 0x05, 0x25, 0x44, 0x84, 0xC0, 0xF8, 0xFF, 0x0F, 0x66] {
            for first in 0..=u8::MAX {
                for second in 0..=u8::MAX {
                    let bytes = padded(&[first, second, third], tail);
                    found.extend((1..=bytes.len()).filter_map(|len| mismatch(bytes.get(..len).unwrap_or_default())));
                }
            }
        }
    }
    found
}

/// 0F で始まる命令の 2 バイト目と ModRM の全ての組み合わせを、`prefixes` のそれぞれの後に置いた列を `mismatch` に渡し、
/// 食い違いを集める。
pub fn two_byte_opcodes(prefixes: &[&[u8]], mut mismatch: impl FnMut(&[u8]) -> Option<String>) -> Vec<String> {
    let mut found = Vec::new();
    for prefix in prefixes {
        for opcode in 0..=u8::MAX {
            for modrm in 0..=u8::MAX {
                found.extend(mismatch(&padded(&[prefix, &[0x0F, opcode, modrm][..]].concat(), 0x11)));
            }
        }
    }
    found
}
