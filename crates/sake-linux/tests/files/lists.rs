//! ディレクトリの列挙の照合。

use std::fmt::Write as _;

use proptest::prelude::*;

use crate::bench::Bench;
use crate::calls::scenes_agree;
use crate::scenes::{listing, operation};

/// 名前を作り、消し、付け替えながら、一部だけを読み、位置を動かし、触れられない番地へ書かせても、順番・位置・中身・時刻が Linux の通り。
#[test]
fn listing_matches_linux() {
    let mixed = prop_oneof![3 => operation(), 4 => listing()];
    scenes_agree(mixed, (60, 40), 1, |scene| format!("@\n~\n39 'a 493\n5 '. 65536 0\n5 'a 65536 0\n~\n{}\n~\n{}", scene.join("\n~\n"), whole()));
}

/// 触れられない番地の手前のどの長さへ書かせても、名前の並びの書かれた部分が Linux の通り。始めの番号の欄は、機械ごとに違うので見ない。
#[test]
fn listing_into_little_room_matches_linux() {
    let mut lines = String::new();
    for name in ["n", "seven-7", "twelve-bytes"] {
        for call in ["220 3", "141 3", "89 3"] {
            let first = if call == "220 3" { 8 } else { 4 };
            for room in first + 1..=name.len() + 28 {
                let rest = room - first;
                write!(lines, "@\n39 'a 493\n5 'a/{name} 65 420\n6 3\n5 'a 65536 0\n331 >8 2048\n5 'p 66 420\n4 6 '{} 60\n180 6 ^{room} {room} 0 0\n19 3 2 0\n{call} ^{room} 200\n4 5 ^{rest} {rest}\n3 4 >{rest} {rest}\n19 3 0 1\n", "p".repeat(60)).unwrap();
            }
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// 場面の終わりに、残った全てのディレクトリを列挙し、その時刻を見る行。
fn whole() -> String {
    let mut lines = String::new();
    for name in [".", "a", "b", "c", "a/a", "a/b", "b/a", "c/a"] {
        writeln!(lines, "436 3 999 0\n5 '{name} 65536 0\n220 3 >2048 2048\n220 3 >64 64\n19 3 0 1\n141 3 >0 0\n383 -100 '{name} 0 4095 >256").unwrap();
    }
    lines
}
