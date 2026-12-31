//! パイプ、長さの境目、sendfile の照合。

use std::fmt::Write as _;

use crate::bench::{Bench, HERE, spoken};
use crate::calls::scenes_agree;
use crate::scenes::piping;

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
    for abi in HERE {
        let lines = spoken(*abi, &scene(66));
        let (linux, _) = bench.native(*abi, &lines).unwrap();
        if !linux.out.lines().any(|answer| answer == "-22") {
            let wrong = bench.wrong_as(*abi, &lines).unwrap();
            assert!(wrong.is_empty(), "{wrong:?}");
        }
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

/// ディレクトリからの sendfile は断られるが、写す先がパイプの他なら読んだことになる。
#[test]
fn sending_a_directory_matches_linux() {
    sending_agrees("39 'a 493\n5 'a 65536 0", &[0, 1], &["187 T 3 0 N", "187 T 3 <02000000 N", "239 T 3 <0200000000000000 N"]);
}
