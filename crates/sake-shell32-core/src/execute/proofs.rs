//! 動詞の性質。

use super::{Verb, verb_of};

/// 四単位までの動詞で `open` として読むのは、空か大文字小文字を区別しない `open` だけ。
#[kani::proof]
#[kani::unwind(16)]
fn shell_execute_verb() {
    let units: [u16; 4] = kani::any();
    let len: usize = kani::any_where(|&len| len <= 4);
    let text = &units[..len];
    let open = len == 4 && text.iter().zip(*b"open").all(|(&unit, byte)| unit == u16::from(byte) || unit == u16::from(byte - 32));
    assert_eq!(verb_of(Some(text)) == Some(Verb::Default), len == 0 || open);
}
