//! ファイルのシステムコールの照合と、その行の枠。

use std::fmt::Write as _;

use proptest::prelude::*;
use sake_files::Reading;
use sake_linux::abi::Abi;
use sake_linux::stack::Identity;

use crate::bench::{Bench, HERE, sake, spoken};
use crate::scenes::{name, operation, piping, touching, words};
use crate::settle::unhex;

/// macOS の列 (crates/sake-files/tests/macos) の、数の読み方。
fn number(word: &str) -> i64 {
    let (digits, sign) = word.strip_prefix('-').map_or((word, 1), |digits| (digits, -1));
    let (digits, base) = match digits.strip_prefix("0x") {
        Some(digits) => (digits, 16),
        None if digits.len() > 1 && digits.starts_with('0') => (digits, 8),
        None => (digits, 10),
    };
    i64::from_str_radix(digits, base).unwrap().wrapping_mul(sign)
}

/// macOS の open の旗を、i386 の Linux の旗にする。
fn flags(bits: i64) -> i64 {
    const PAIRS: [(i64, i64); 13] = [(1, 1), (2, 2), (4, 0o4000), (8, 0o2000), (0x40, 0o20000), (0x80, 0o4_010_000), (0x100, 0o400_000), (0x200, 0o100), (0x400, 0o1000), (0x800, 0o200), (0x10_0000, 0o200_000), (0x40_0000, 0o10000), (0x100_0000, 0o2_000_000)];
    PAIRS.iter().filter(|(mac, _)| bits & mac != 0).fold(0, |all, (_, linux)| all | linux)
}

/// macOS の列の操作一つの、Linux のシステムコールの行。Linux に同じ使い方の無いものは `None`。
fn translated(operation: &str) -> Option<String> {
    let words: Vec<&str> = operation.split_ascii_whitespace().collect();
    let name = |word: &str| format!("'{}", if word == "''" { "" } else { word });
    Some(match *words {
        ["read", fd, count] => format!("3 {fd} >{} {}", number(count), number(count)),
        ["pread", fd, count, at] => format!("180 {fd} >{} {} {} {}", number(count), number(count), number(at), number(at) >> 32),
        ["write", fd, data] => format!("4 {fd} '{data} {}", data.len()),
        ["pwrite", fd, data, at] => format!("181 {fd} '{data} {} {} {}", data.len(), number(at), number(at) >> 32),
        // (向き 3 は、読み書きできない記述子を開く、Linux だけの使い方)
        ["open", _, bits, _] if number(bits) & 3 == 3 => return None,
        ["open", path, bits, mode] => format!("5 {} {} {}", name(path), flags(number(bits)), number(mode)),
        ["close", fd] => format!("6 {fd}"),
        ["link", from, to] => format!("9 {} {}", name(from), name(to)),
        ["unlink", path] => format!("10 {}", name(path)),
        ["chdir", path] => format!("12 {}", name(path)),
        ["chmod", path, mode] => format!("15 {} {}", name(path), number(mode)),
        ["access", path, want] => format!("33 {} {}", name(path), number(want)),
        ["dup", fd] => format!("41 {fd}"),
        ["dup2", fd, to] => format!("63 {fd} {to}"),
        ["pipe"] => "42 >8".to_owned(),
        ["symlink", to, path] => format!("83 {} {}", name(to), name(path)),
        ["readlink", path, count] => format!("85 {} >{} {}", name(path), number(count).max(0), number(count)),
        ["umask", mask] => format!("60 {}", number(mask)),
        ["fcntl", fd, "4", value] => format!("221 {fd} 4 {}", flags(number(value)) & !0o20000),
        ["fcntl", fd, command, value] => format!("221 {fd} {} {}", if command == "67" { "1030" } else { command }, number(value)),
        ["rename", from, to] => format!("38 {} {}", name(from), name(to)),
        ["mkdir", path, mode] => format!("39 {} {}", name(path), number(mode)),
        ["rmdir", path] => format!("40 {}", name(path)),
        ["lseek", fd, at, whence] => format!("140 {fd} {} {} >8 {}", number(at) >> 32, number(at), match number(whence) {
            3 => 4,
            4 => 3,
            other => other,
        }),
        ["truncate", path, size] => format!("193 {} {} {}", name(path), number(size), number(size) >> 32),
        ["ftruncate", fd, size] => format!("194 {fd} {} {}", number(size), number(size) >> 32),
        ["stat", path] => format!("195 {} >96", name(path)),
        ["lstat", path] => format!("196 {} >96", name(path)),
        ["fstat", fd] => format!("197 {fd} >96"),
        _ => panic!("知らない操作 {words:?}"),
    })
}

/// 本物の macOS に出した操作の列の、Linux の行。
pub(super) fn suites() -> Vec<String> {
    const SUITES: [&str; 5] = [
        include_str!("../../../sake-files/tests/macos/open.txt"),
        include_str!("../../../sake-files/tests/macos/names.txt"),
        include_str!("../../../sake-files/tests/macos/descriptors.txt"),
        include_str!("../../../sake-files/tests/macos/rights.txt"),
        include_str!("../../../sake-files/tests/macos/programs.txt"),
    ];
    let lines = |suite: &str| {
        let mut lines = String::new();
        for line in suite.lines() {
            if line.starts_with("case ") {
                lines.push_str("@\n");
            } else if let Some(line) = translated(line.split_once(" = ").unwrap().0) {
                writeln!(lines, "{line}").unwrap();
            }
        }
        lines
    };
    SUITES.map(lines).into()
}

/// 本物の macOS に出した操作の列の全てを、この機械の Linux にも出し、sake の答えが同じ。
#[test]
fn the_recorded_sequences_match_linux() {
    let bench = Bench::new().unwrap();
    let wrong: Vec<String> = suites().iter().flat_map(|lines| bench.wrong(lines).unwrap()).collect();
    assert!(wrong.is_empty(), "{} 件:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n\n"));
}

/// 場面の終わりに、残った木と記述子の全てを見る行。
pub(super) fn survey() -> String {
    let mut lines = String::new();
    for name in [".", "a", "b", "c", "a/a", "a/b", "a/c", "b/a", "b/b", "b/c", "c/a", "c/b", "c/c"] {
        writeln!(lines, "196 '{name} >96\n85 '{name} >200 200").unwrap();
    }
    for fd in 3..8 {
        writeln!(lines, "197 {fd} >96\n221 {fd} 3 0\n221 {fd} 1 0\n19 {fd} 0 1\n180 {fd} >64 64 0 0").unwrap();
    }
    lines
}

/// `operation` の、`longest` 個より短い列の場面を `count` 個並べたものを `cases` 通り作り、`framed` の行にして、答えがこの機械の Linux と
/// 同じことを確かめる。違いは場面ごとに短く見せるので、縮めない。
pub(super) fn scenes_agree(operation: impl Strategy<Value = String>, (longest, count): (usize, usize), cases: u32, framed: impl Fn(&[String]) -> String) {
    let bench = Bench::new().unwrap();
    let scenes = prop::collection::vec(prop::collection::vec(operation, 1..longest), count);
    proptest!(ProptestConfig { max_shrink_iters: 0, ..ProptestConfig::with_cases(cases) }, |(scenes in scenes)| {
        // (前の場面の終わりの行と、次の場面の始まりがつながらないようにする)
        let lines = scenes.iter().map(|scene| framed(scene).trim_end_matches('\n').to_owned() + "\n").collect::<Vec<_>>().concat();
        bench.agree(&lines)?;
    });
}

/// パイプのページへの分かれ方が決めること (どこまで入るか、途中で触れられない番地に当たるとどこまで進むか) が、この機械の Linux の通り。
#[test]
fn pipes_match_linux() {
    scenes_agree(piping(), (40, 40), 20, |scene| format!("@\n331 >8 2048\n5 'a 66 420\n4 5 ^20000 20000\n{}\n", scene.join("\n")));
}

/// 読む側の無いパイプへ書くと、内容の番地と長さによらず EPIPE。何も書かなければ 0。
#[test]
fn writing_without_a_reader_matches_linux() {
    let lines = "@\n331 >8 2048\n5 'a 66 493\n4 5 'x 1\n6 3\n4 4 'x 1\n4 4 16 4\n4 4 16 0\n4 4 ^3 9\n187 4 5 0 4\n187 4 5 <00000000 0\n168 <0400000004000000 1 0\n";
    Bench::new().unwrap().agree(lines).unwrap();
}

/// 位置の上限の近くでは、どの種類・向きの記述子でも、終わりが上限を超える読み書きを Linux の通りに断る。
#[test]
fn transfers_end_within_the_positions_as_linux() {
    let mut lines = String::new();
    for opening in ["5 'a 32834 493", "5 'a 32833 493", "5 'a 33858 493", "5 'a 32832 493", "39 'a 493\n5 'a 65536 0"] {
        for back in [0, 1, 3] {
            let low = u32::MAX - back;
            writeln!(lines, "@\n{opening}\n140 3 2147483647 {low} >8 0").unwrap();
            for count in [0, 1, 3, 4] {
                writeln!(lines, "3 3 >4 {count}\n4 3 'abcd {count}\n145 3 [4:{count},4:0 2\n146 3 [4:{count},4:0 2\n180 3 >4 {count} {low} 2147483647\n181 3 'abcd {count} {low} 2147483647\n19 3 0 1").unwrap();
            }
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// 開いたファイルを 2 GiB より長くする。大きなファイルの印が無い記述子への ftruncate64 は、古い Linux だけが EINVAL で断るので、
/// この機械が断らなければその答えと比べる。
#[test]
fn resizing_a_descriptor_far_matches_linux() {
    let bench = Bench::new().unwrap();
    let scene = |flags: u32| format!("@\n5 'a {flags} 493\n194 3 2147483647 0\n195 'a >96\n194 3 2147483648 0\n195 'a >96\n194 3 705032704 1\n195 'a >96\n194 3 0 0\n");
    bench.agree(&scene(32834)).unwrap();
    let (linux, _) = bench.native(&spoken(HERE, &scene(66))).unwrap();
    if !linux.out.lines().any(|answer| answer == "-22") {
        bench.agree(&scene(66)).unwrap();
    }
}

/// 同じ長さにする truncate と ftruncate が、内容を置いているか、使う人になる印があるかのどの組でも、時刻と権限を Linux の通りに変える。
#[test]
fn resizing_to_the_same_length_matches_linux() {
    let mut lines = String::new();
    for (making, size) in [("", 0), ("4 3 'abc 3\n", 3), ("193 'a 9000 0\n", 9000), ("4 3 'abc 3\n193 'a 9000 0\n", 9000), ("4 3 'abc 3\n193 'a 0 0\n", 0)] {
        for mode in [493, 3565] {
            for call in ["193 'a", "194 3", "92 'a", "93 3"] {
                write!(lines, "@\n~\n5 'a 32834 420\n{making}15 'a {mode}\n~\n{call} {size} 0\n~\n383 -100 'a 256 4095 >256\n").unwrap();
            }
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// 行 `opening` で開いたもの (記述子 3) から、パイプ (5) とファイル (6) へ、`counts` の長さを `calls` のどの sendfile (`T` が写す先、
/// `N` が長さ) でも二度ずつ写し、答えと読んだ時刻がこの機械の Linux と同じことを確かめる。
fn sending_agrees(opening: &str, counts: &[u32], calls: &[&str]) {
    let mut lines = String::new();
    for to in [5, 6] {
        for count in counts {
            for call in calls {
                let send = call.replace('T', &to.to_string()).replace('N', &count.to_string());
                write!(lines, "@\n~\n{opening}\n331 >8 2048\n5 'b 66 493\n~\n{send}\n383 3 ' 4096 4095 >256\n~\n{send}\n383 3 ' 4096 4095 >256\n").unwrap();
            }
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// ファイルの終わりと位置の上限からの sendfile が、写す先・位置の渡し方・長さのどの組でも Linux の通り。
#[test]
fn sending_from_the_end_matches_linux() {
    sending_agrees("5 'a 66 493", &[0, 1, 7], &["187 T 3 0 N", "187 T 3 <02000000 N", "187 T 3 <feffff7f N", "187 T 3 <ffffff7f N", "239 T 3 <0200000000000000 N", "239 T 3 <ffffff7f00000000 N", "239 T 3 <feffffffffffff7f N", "239 T 3 <ffffffffffffff7f N", "239 T 3 <ffffffffffffffff N", "239 99 3 <ffffffffffffff7f N"]);
}

/// 同じファイルの重なる範囲への sendfile は、x86 では先に書いた内容を後で読む。写す前に無かった所までは読まない。
/// 他の CPU のカーネルは写し方が違い、この機械の Linux と比べられるのは x86 だけ。
#[cfg(target_arch = "x86_64")]
#[test]
fn sending_into_the_same_file_matches_linux() {
    let mut lines = String::new();
    for (start, position) in [(0, 1), (2, 5), (0, 3), (3, 3), (5, 2), (0, 9)] {
        for count in [1, 4, 8, 4096, 70000] {
            writeln!(lines, "@\n5 'a 66 493\n4 3 'abcdefgh 8\n19 3 {position} 0\n239 3 3 <{start:02x}00000000000000 {count}\n19 3 0 1\n19 3 0 0\n3 3 >64 64").unwrap();
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// ディレクトリからの sendfile は断られるが、写す先がパイプの他なら読んだことになる。
#[test]
fn sending_a_directory_matches_linux() {
    sending_agrees("39 'a 493\n5 'a 65536 0", &[0, 1], &["187 T 3 0 N", "187 T 3 <02000000 N", "239 T 3 <0200000000000000 N"]);
}

/// 場面の終わりに、残った木と開いたものの時刻を見る行。
pub(super) fn hours() -> String {
    let mut lines = String::new();
    for name in [".", "a", "b", "c", "a/a", "a/b", "b/a", "b/c", "c/a"] {
        writeln!(lines, "383 -100 '{name} 256 4095 >256").unwrap();
    }
    for fd in 3..8 {
        writeln!(lines, "383 {fd} ' 4096 4095 >256\n197 {fd} >96").unwrap();
    }
    lines
}

/// 乱数のシステムコールの列の、一つ一つを違う時刻に呼んだとき、どの時刻がどの呼び出しのものになるかが、この機械の Linux の通り。
#[test]
fn times_match_linux() {
    let quiet = prop_oneof![
        10 => operation(),
        1 => (name(), 0..3u32).prop_map(|(name, access)| format!("5 {name} {} 0", access | 0o1_004_000)),
        1 => (3..7i32).prop_map(|fd| format!("221 {fd} 4 {}", 0o1_004_000)),
    ];
    scenes_agree(quiet, (30, 40), 1, |scene| format!("@\n~\n{}\n~\n{}", scene.join("\n~\n"), hours()));
}

/// 開けても断られても、読んだことになるリンクが、この機械の Linux の通り。
#[test]
fn opening_marks_the_links_it_follows_as_linux() {
    let mut lines = String::new();
    for target in ["a", "none", "c", "d/"] {
        for flags in [0, 0o1, 0o100, 0o101, 0o1000, 0o200_000] {
            for (large, refuse) in [(0, 0), (0o100_000, 0), (0, 0o400_000), (0o100_000, 0o400_000)] {
                write!(lines, "@\n5 'a 33090 420\n194 3 2147483648 0\n39 'd 493\n304 '{target} -100 'c\n~\n5 'c {} 420\n~\n383 -100 'c 256 4095 >256\n383 -100 'a 256 4095 >256\n", flags | large | refuse).unwrap();
            }
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// 時刻を頼まれた値にする操作の答えと、その後の全ての時刻が、この機械の Linux の通り。
#[test]
fn touching_matches_linux() {
    let mixed = prop_oneof![2 => operation(), 1 => touching()];
    scenes_agree(mixed, (30, 40), 1, |scene| format!("@\n~\n5 'a 66 493\n331 >8 2048\n{}\n~\n{}", scene.join("\n~\n"), hours()));
}

/// 時間を待つシステムコールの答えが、この機械の Linux の通り。
#[test]
fn sleeping_matches_linux() {
    let mut lines = "@\n162 16 0\n162 0 0\n36\n80 -1 0\n205 -1 0\n".to_owned();
    for time in [[0, 0], [0, 1000], [0, 999_999_999 + 1], [u32::MAX, 0], [0, u32::MAX]] {
        writeln!(lines, "162 <{} >8", time.map(words).concat()).unwrap();
        for clock in [0, 1, 3, 4, 5, 6, 7, 10, 11, 12] {
            for flags in 0..3 {
                writeln!(lines, "267 {clock} {flags} <{} >8", time.map(words).concat()).unwrap();
                writeln!(lines, "407 {clock} {flags} <{} >16", [time[0], if time[0] == u32::MAX { u32::MAX } else { 0 }, time[1], 7].map(words).concat()).unwrap();
            }
            writeln!(lines, "267 {clock} 0 16 0").unwrap();
        }
    }
    Bench::new().unwrap().agree(&lines).unwrap();
}

/// 待つと、頼んだ時間だけ時計が進む。時刻で頼めば、その時刻まで。
#[test]
fn sleeping_takes_the_asked_time() {
    // (試験のホストの壁時計は 2026 年 1 月 1 日から始まる)
    let lines = format!("162 <{} 0\n265 1 >8\n267 1 1 <{} 0\n265 1 >8\n267 0 1 <{} 0\n265 0 >8\n", [10, 5].map(words).concat(), [70, 0].map(words).concat(), [1_767_225_700u32, 9].map(words).concat());
    let identity = Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };
    for abi in [Abi::I386, Abi::Arm64] {
        let seen = sake(abi, identity, Reading::Relative, &spoken(abi, &lines)).unwrap();
        let seconds: Vec<u32> = seen.out.lines().skip(1).step_by(2).filter_map(|line| Some(u32::from_le_bytes(unhex(line.split_once(' ')?.1)[..4].try_into().unwrap()))).collect();
        assert_eq!(seconds, [10, 70, 1_767_225_700], "{}", seen.out);
    }
}

/// 触れられない番地から書くと EFAULT で、位置も大きさも変わらない。
///
/// 版 6.15 からの Linux は、断る前にファイルのページを一つ用意し、大きさ 0 のまま `st_blocks` を 8 にする。sake は名乗る版 (6.8) の
/// 通り先に番地を確かめるので、`st_blocks` はここでも乱数の列でも見ない。
#[test]
fn writing_from_nowhere_matches_linux() {
    let lines = "@\n5 'a 66 493\n4 3 16 4\n19 3 0 1\n19 3 0 2\n3 3 >4 4\n181 3 16 4 0 0\n19 3 0 2\n331 >8 2048\n4 5 16 4\n3 4 >4 4\n@\n5 'a 66 493\n4 3 'abc 3\n~\n19 3 0 0\n4 3 16 4\n197 3 >96\n~\n181 3 16 4 0 0\n197 3 >96\n~\n3 3 16 4\n197 3 >96\n~\n146 3 [0:0,0:0 2\n4 3 'x 0\n197 3 >96\n";
    Bench::new().unwrap().agree(lines).unwrap();
}

/// 乱数のシステムコールの列の答えと、残った木が、この機械の Linux の通り。
#[test]
fn files_match_linux() {
    // 一度の実行に多くの場面を並べ、起動の時間を分け合う。
    scenes_agree(operation(), (30, 60), 40, |scene| format!("@\n{}\n{}", scene.join("\n"), survey()));
}
