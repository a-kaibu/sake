//! 一つのファイルの事実の試験。

use super::Facts;

/// 別名・マクロの引数・glob を通した道筋を解く。
#[test]
fn paths_are_resolved_through_aliases_macros_and_globs() {
    let read = |text: &str| Facts::read(text).unwrap().paths.into_iter().map(|(_, path)| path).collect::<Vec<_>>();
    assert!(read("use std as p; fn f() { p::fs::read(1); }").contains(&"std::fs::read".to_owned()));
    assert!(read("extern crate std as p; fn f() { p::env::args(); }").contains(&"std::env::args".to_owned()));
    assert!(read("fn f() { vec![std::fs::read(1)]; }").contains(&"std::fs::read".to_owned()));
    assert!(read("use std::{io::*, time::{Instant as I}};").contains(&"std::io::*".to_owned()));
}
