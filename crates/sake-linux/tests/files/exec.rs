//! プログラムの入れ替え (execve・execveat) の照合。入れ替わった guest/linux/calls.c が、渡されたものと残っているものを書く。

use std::fmt::Write as _;

use proptest::prelude::*;

use sake_linux::abi::Abi;

use crate::bench::{Bench, HERE, spoken};
use crate::calls::scenes_agree;
use crate::scenes::{operation, words};

/// 始めのディレクトリに、まだ無ければ、動いているプログラムの写しを `p` に置く行。
const FIRST: &str = "@\n5 '/proc/self/exe 32768 0\n5 '../p 193 493\n187 4 3 0 1000000\n";
/// 新しい場面を始め、その写しを `a` に置く行。
const COPY: &str = "@\n5 '../p 32768 0\n5 'a 577 493\n187 4 3 0 1000000\n6 4\n6 3";

/// 場面の全ての行 `lines` の答えが、この機械の Linux と同じ。
fn agree(lines: &[String]) {
    Bench::new().unwrap().agree(&format!("{FIRST}{}", lines.concat())).unwrap();
}

/// 実行ファイルの内容を変えない操作か (内容の切れた実行ファイルは、動いてからページを読むところで終わる)。
fn keeps_contents(line: &str) -> bool {
    const TRUNCATE: u32 = 0o1000;
    let parts: Vec<&str> = line.split(' ').collect();
    let flags = |at: usize| parts.get(at).is_some_and(|flags| flags.parse::<u32>().unwrap() & TRUNCATE == 0);
    match parts[0] {
        "4" | "8" | "181" | "187" | "193" | "194" | "239" => false,
        "5" => flags(2),
        "295" => flags(3),
        _ => true,
    }
}

/// 内容 `text` のファイルを、名前 `name` に置く行。
fn written(name: &str, text: &str) -> String {
    let hex = text.bytes().fold(String::new(), |hex, byte| hex + &words(u32::from(byte))[..2]);
    format!("5 '{name} 577 493\n4 3 <{hex} {}\n6 3", text.len())
}

/// 引数・環境・記述子・シグナル・別のスタック・止めるシグナル・スレッドの領域・動いているプログラムの名前と、断る理由が Linux の通り。
#[test]
fn running_programs_match_linux() {
    let act = |signal: u32, handler: u32| format!("174 {signal} <{} 0 8", [handler, 0x0800_0004, 0, 0x202, 0].map(words).concat());
    let scenes: Vec<String> = [
        // 引数と環境。無い並び、空の並び、空の文字列、長い文字列。
        "11 'a {x,y,,z {A=b,C", "11 'a 0 0", "11 'a {,x {,", "11 './a {#5000,= {#131071", "11 '/proc/self/exe {cat {B=c",
        "11 '/proc/self/exe {cat 0\n11 'a {b 0\n11 '/proc/self/exe {c 0\n11 'a/ {c 0",
        // 触れられない番地と、その順。
        "11 1 {a 0\n11 'zz * *\n11 'a 1 0\n11 'a {a 1\n11 'a {a,* {b\n11 'a {b {a,*\n11 'a {#131072 {a,*\n11 'a {*,#131072 {b\n11 'a {#131072,* {b",
        // 断る理由。
        "11 'zz {a 0\n11 ' {a 0\n11 '. {a 0\n11 '/ {a 0\n11 'a/b {a 0\n39 'd 493\n11 'd {a 0\n11 'd/ {a 0\n83 'l 'l\n11 'l {a 0\n11 '/proc/self {a 0\n11 '/proc/self/exe/ {a 0\n11 '/proc/self/exe/x {a 0",
        "15 'a 420\n11 'a {a 0\n15 'a 73\n11 'a {x 0\n5 'a 0 0\n15 'a 0\n11 '/proc/self/exe {y 0",
        // 残るものと、残らないもの。
        "5 'a 32768 0\n5 'a 557056 0\n19 3 100 0\n221 3 1030 9\n41 3\n60 63\n5 'b 65 511\n12 '/\n358 3 'zz {a 0 0\n133 1000\n11 '/proc/self/exe {a 0\n60 0\n3 3 >4 4",
        &format!("{}\n{}\n{}\n{}\n175 0 <00020000ffffffff 0 8\n186 <001000000000000000200000 0\n11 'a {{a 0\n11 'a {{b 0", act(10, 1), act(12, 0x1000), act(17, 0), act(64, 1)),
        "186 <001000000000000000200000 0\n11 'a {a 0", "186 <001000000000008000200000 0\n11 'a {a 0",
        "243 <ffffffff00100000ffff000051000000\n11 'a {a 0", "172 15 'renamed\n11 'a {a 0",
        "39 'd 493\n9 'a 'd/0123456789abcdefgh\n11 'd/0123456789abcdefgh {a 0\n38 'd 'e\n11 '/proc/self/exe {b 0",
        // 動いているプログラムの名前を付け替え、外し、置き換え、ディレクトリごと消す。
        "39 'd 493\n9 'a 'd/p\n11 'd/p {a 0\n38 'd/p 'q\n11 '/proc/self/exe {b 0\n10 'q\n11 '/proc/self/exe {c 0\n9 'a 'q\n11 '/proc/self/exe {d 0\n10 'a\n11 '/proc/self/exe {e 0",
        "39 'd 493\n9 'a 'd/p\n11 'd/p {a 0\n10 'd/p\n38 'd 'e\n11 '/proc/self/exe {b 0\n40 'e\n11 '/proc/self/exe {c 0\n195 '/proc/self/exe >96\n11 'a {d 0\n195 '. >96",
        "9 'a 'b\n11 'a {a 0\n38 'a 'b\n11 '/proc/self/exe {b 0\n83 'a 'l\n11 'l {c 0\n9 'b 'a\n11 'l {d 0\n38 'l 'a\n11 '/proc/self/exe {e 0",
        // 動いている間は書けず、書けるように開いている間は動かせない。
        "11 'a {a 0\n5 'a 1 0\n5 'a 2 0\n5 'a 512 0\n92 'a 0 0\n5 '/proc/self/exe 1 0\n5 '/proc/self/exe 131072 0\n5 '/proc/self/exe 65 420\n5 '/proc/self/exe 193 420\n15 'a 292\n5 'a 1 0",
        "5 'a 1 0\n11 'a {a 0\n41 3\n6 3\n11 'a {a 0\n6 4\n11 'a {a 0\n5 'a 1025 0",
        "9 'a 'b\n11 'a {a 0\n5 'b 1 0\n10 'a\n5 'b 1 0\n11 '/proc/self/exe {b 0",
        // 読んだ時刻。
        "~\n11 'a {a 0\n~\n195 'a >96\n~\n~\n195 'a >96",
        // execveat。
        "39 'd 493\n9 'a 'd/p\n5 'd 65536 0\n358 3 'p {a 0 0\n358 3 'p {a 0 1\n358 3 '/proc/self/exe {a 0 0\n358 -100 'a {a {b 0\n358 3 'zz {a 0 0\n358 99 'p {a 0 0\n358 99 '/proc/self/exe {a 0 0\n358 3 ' {a 0 0\n6 3\n358 3 'p {a 0 0",
        "83 'a 'l\n358 -100 'l {a 0 256\n358 -100 'a {a 0 256\n358 -100 '/proc/self/exe {a 0 256\n5 'a 0 0\n358 3 'p {a 0 0",
    ].map(|scene| format!("{FIRST}{COPY}\n{scene}\n")).into();
    agree(&scenes);
}

/// 引数と環境の合計が、上限ちょうどなら動き、1 バイト多ければ断られる。
#[test]
fn the_longest_arguments_match_linux() {
    // 2 MiB から、番地 17 個と名前 (`a` と終わりの 0) を引いた残り。
    let last = 2 * 1024 * 1024 - 17 * 8 - 2 - 15 * 131_072 - 2;
    let long = format!("#131071{}", ",=".repeat(14));
    let lines: Vec<String> = [last - 1, last, last + 1].iter().map(|len| format!("{COPY}\n11 'a {{{long},#{len} {{b\n11 'a {{b {{{long},#{len}\n")).collect();
    agree(&lines);
}

/// `#!` のファイルの読み手・引数・名前と、断る理由が Linux の通り。
#[test]
fn scripts_run_as_on_linux() {
    let long = |len: usize| format!("#!{}a\n", "./".repeat(len));
    let texts = ["", "#", "#!", "#!\n", "#! \t\n", "#!a", "#!a\n", "#! \ta \t\n", "#!a  b c\t\nrest", "#!a b\0c\n", "#!a\0b\n", "#!a b", "#!zz\n", "#!.\n", "#!s\n", "#!/proc/self/exe x\n", "text\n", "\u{7f}ELF", "\u{7f}ELF\u{1}\u{1}\u{1}"].map(str::to_owned);
    let texts = texts.into_iter().chain([125, 126, 127, 128].map(long)).chain([240, 250, 251, 252, 260].map(|len| format!("#!a {}\n", "x".repeat(len))));
    let mut lines: Vec<String> = texts.map(|text| format!("{COPY}\n{}\n11 's {{one,two {{E=f\n11 's 0 0\n~\n195 's >96\n195 'a >96\n", written("s", &text))).collect();
    // 読み手の重なりは五つまで。
    let mut chain = format!("{COPY}\n{}", written("s1", "#!a 1\n"));
    for at in 2..=7 {
        chain = format!("{chain}\n{}", written(&format!("s{at}"), &format!("#!s{} {at}\n", at - 1)));
    }
    lines.extend((4..=7).map(|at| format!("{chain}\n11 's{at} {{a,b 0\n")));
    // 書けるように開いた読み手、実行できない読み手、記述子を通した名前。
    let script = written("s", "#!a x\n");
    lines.extend([
        "5 'a 1 0\n11 's {a 0\n6 3\n5 's 1 0\n11 's {a 0", "15 's 420\n11 's {a 0\n15 's 73\n15 'a 420\n11 's {a 0\n15 'a 73\n11 's {a 0",
        "5 '. 65536 0\n358 3 's {a,b 0 0\n358 3 's {a,b 0 0\n5 '. 589824 0\n358 4 's {a 0 0\n358 4 'a {a 0 0",
        "11 's {a 0\n5 's 1 0\n5 'a 1 0",
    ].map(|scene| format!("{FIRST}{COPY}\n{script}\n{scene}\n")));
    agree(&lines);
}

/// 実行ファイルのヘッダの、壊れた所ごとの終わり方が Linux の通り。
#[test]
fn broken_programs_match_linux() {
    // 始めの 64 バイトまでの一か所ずつを替える: 種類、CPU、版、表の位置、表の一つの長さと数。
    let bench = Bench::new().unwrap();
    for abi in HERE {
        let mut places = vec![(0, "00"), (4, "00"), (16, "0100"), (16, "0400")];
        places.extend(match abi {
            Abi::I386 => [(18, "2800"), (18, "b700"), (28, "00000100"), (28, "ffffff7f"), (42, "2100"), (42, "0000"), (44, "0000"), (44, "ffff"), (44, "0108")],
            Abi::Arm64 => [(18, "0300"), (18, "3e00"), (32, "00000100"), (32, "ffffff7f"), (54, "3900"), (54, "0000"), (56, "0000"), (56, "ffff"), (56, "0104")],
            Abi::X64 => [(18, "0300"), (18, "b700"), (32, "00000100"), (32, "ffffff7f"), (54, "3900"), (54, "0000"), (56, "0000"), (56, "ffff"), (56, "0104")],
        });
        let mut lines = String::new();
        for (at, bytes) in places {
            write!(lines, "{COPY}\n5 'a 1 0\n19 3 {at} 0\n4 3 <{bytes} {}\n6 3\n11 'a {{x 0\n", bytes.len() / 2).unwrap();
        }
        let wrong = bench.wrong_as(*abi, &spoken(*abi, &format!("{FIRST}{lines}"))).unwrap();
        assert!(wrong.is_empty(), "{} 件:\n{}", wrong.len(), wrong[..wrong.len().min(6)].join("\n\n"));
    }
}

/// 乱数の、名前の付け替えと書き込みと権限の間の入れ替え。
#[test]
fn random_runs_match_linux() {
    let name = prop_oneof![4 => Just("a"), 2 => Just("b"), 1 => Just("c"), 1 => Just("a/a"), 2 => Just("/proc/self/exe"), 1 => Just("./b")];
    let run = (name, prop_oneof![Just("{"), Just("{x"), Just("{x,,y")], prop_oneof![Just("0"), Just("{E")]).prop_map(|(name, arguments, environment)| format!("11 '{name} {arguments} {environment}"));
    let place = prop_oneof![
        Just("9 'a 'b".to_owned()),
        Just("15 'a 493\n15 'b 493".to_owned()),
        Just("221 3 2 1".to_owned()),
    ];
    let mixed = prop_oneof![4 => operation().prop_filter("内容を変えない", |line| keeps_contents(line)), 3 => run, 1 => place];
    let script = written("c", "#!a\u{b}x\n");
    scenes_agree(mixed, (40, 20), 1, |scene| format!("{FIRST}{COPY}\n{script}\n{}\n85 '/proc/self/exe >8 1", scene.join("\n")));
}
