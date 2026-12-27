//! 動詞と表示の指定の性質。

use super::{Verb, shown, verb_of};

/// 四単位までの動詞で既定になるのは、大文字小文字を区別しない `open` だけ。
#[kani::proof]
#[kani::unwind(7)]
fn shell_execute_verb() {
    let units: [u16; 4] = kani::any();
    let len: usize = kani::any_where(|&len| len <= 4);
    let text = &units[..len];
    let open = len == 4 && text.iter().zip(*b"open").all(|(&unit, byte)| unit == u16::from(byte) || unit == u16::from(byte - 32));
    assert_eq!(verb_of(Some(text)) == Some(Verb::Default), open);
}

/// 受ける表示の指定は、そのままの値で返る。
#[kani::proof]
fn shell_execute_show() {
    let show: u32 = kani::any();
    assert!(shown(show).is_none_or(|passed| u32::from(passed) == show));
}
