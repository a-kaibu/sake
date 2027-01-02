//! 文字列とメモリの関数の、素直な Rust の書き方。

use crate::strings::{Call, SIZE};

/// `at` からの、0 の手前まで。
fn string(buffer: &[u8], at: usize) -> &[u8] {
    let rest = buffer.get(at..).unwrap();
    rest.split(|byte| *byte == 0).next().unwrap()
}

/// 初めに違うバイトの差。
fn difference(a: impl Iterator<Item = u8>, b: impl Iterator<Item = u8>) -> u32 {
    a.zip(b).find(|(a, b)| a != b).map_or(0, |(a, b)| i32::from(a).wrapping_sub(i32::from(b)).cast_unsigned())
}

/// 戻り値 (上の半分は 0) と、呼んだ後のバッファ。
pub(crate) fn model(call: Call, text: &[u8; SIZE]) -> (u64, [u8; SIZE]) {
    let mut buffer = *text;
    let place = |at: usize| u64::try_from(at).unwrap().saturating_add(1);
    let value = match call {
        Call::Copy { to, from, length } | Call::Move { to, from, length } => {
            buffer.copy_within(from..from.saturating_add(length), to);
            place(to)
        }
        Call::Set { to, byte, length } => {
            buffer.get_mut(to..to.saturating_add(length)).unwrap().fill(byte);
            place(to)
        }
        Call::Zero { to, length } => {
            buffer.get_mut(to..to.saturating_add(length)).unwrap().fill(0);
            0
        }
        Call::Compare { a, b, length } => {
            let of = |at: usize| text.iter().copied().skip(at).take(length);
            u64::from(difference(of(a), of(b)))
        }
        Call::Length { at } => u64::try_from(string(text, at).len()).unwrap(),
        Call::CompareText { a, b } => {
            let of = |at: usize| string(text, at).iter().copied().chain([0]);
            u64::from(difference(of(a), of(b)))
        }
        Call::CompareTexts { a, b, length } => {
            let of = |at: usize| string(text, at).iter().copied().chain([0]).take(length);
            u64::from(difference(of(a), of(b)))
        }
        Call::CompareCases { a, b } => {
            let of = |at: usize| string(text, at).iter().copied().chain([0]).map(|byte| byte.to_ascii_lowercase());
            u64::from(difference(of(a), of(b)))
        }
        Call::CompareManyCases { a, b, length } => {
            let of = |at: usize| string(text, at).iter().copied().chain([0]).map(|byte| byte.to_ascii_lowercase()).take(length);
            u64::from(difference(of(a), of(b)))
        }
        Call::Find { at, byte } => {
            let found = string(text, at).iter().copied().chain([0]).position(|each| each == byte);
            found.map_or(0, |offset| place(at.saturating_add(offset)))
        }
        Call::CopyText { to, from } => {
            let copied: Vec<u8> = string(text, from).iter().copied().chain([0]).collect();
            buffer.get_mut(to..to.saturating_add(copied.len())).unwrap().copy_from_slice(&copied);
            place(to)
        }
        Call::CopyTexts { to, from, length } => {
            let copied: Vec<u8> = string(text, from).iter().copied().chain(core::iter::repeat(0)).take(length).collect();
            buffer.get_mut(to..to.saturating_add(length)).unwrap().copy_from_slice(&copied);
            place(to)
        }
        Call::FindLast { at, byte } => {
            let each: Vec<u8> = string(text, at).iter().copied().chain([0]).collect();
            each.iter().rposition(|found| *found == byte).map_or(0, |offset| place(at.saturating_add(offset)))
        }
        Call::Text { at, needle } => {
            let (hay, needle) = (string(text, at), string(text, needle));
            (0..=hay.len()).find(|offset| hay.get(*offset..).unwrap().starts_with(needle)).map_or(0, |offset| place(at.saturating_add(offset)))
        }
        Call::Span { at, accept } => {
            let accept = string(text, accept);
            u64::try_from(string(text, at).iter().take_while(|byte| accept.contains(byte)).count()).unwrap()
        }
        Call::FindByte { at, byte, length } => {
            let found = text.iter().skip(at).take(length).position(|each| *each == byte);
            found.map_or(0, |offset| place(at.saturating_add(offset)))
        }
        // (macOS の memmem は、空の針を見つけない)
        Call::FindBytes { at, length, needle, size } => {
            let hay = text.get(at..at.saturating_add(length)).unwrap();
            let needle = text.get(needle..needle.saturating_add(size)).unwrap();
            let found = if needle.is_empty() { None } else { hay.windows(needle.len()).position(|window| window == needle) };
            found.map_or(0, |offset| place(at.saturating_add(offset)))
        }
        Call::Pattern { to, from, length } => {
            let pattern = text.get(from..from.saturating_add(16)).unwrap();
            buffer.get_mut(to..to.saturating_add(length)).unwrap().iter_mut().zip(pattern.iter().cycle()).for_each(|(to, byte)| *to = *byte);
            0
        }
        Call::Checked { to, length, .. } => {
            buffer.copy_within(32..32_usize.saturating_add(length), to);
            place(to)
        }
    };
    (value, buffer)
}
