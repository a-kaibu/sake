//! 本物の Arm の Linux の答えの記録 (tests/files/arm64.txt)。どの機械でも、同じ行への sake の答えと比べる。
//!
//! 記録は、続く 20 の場面ごとに、機械ごとに違う欄を除いた答えの FNV-1a の値を持つ。取り直すには、Arm の Linux で試験
//! this_arm_machine_is_recorded を走らせ、できた target/tmp/arm64-files.txt を tests/files/arm64.txt に写す。

use proptest::prelude::*;
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;
use sake_files::Reading;
use sake_linux::abi::Abi;
use sake_linux::stack::Identity;

use crate::bench::{sake, spoken};
use crate::calls::{hours, suites, survey};
use crate::real::Finish;
use crate::scenes::{listing, operation, piping, touching};

const RECORD: &str = include_str!("arm64.txt");
/// 記録の一つの値が持つ場面の数。
const TOGETHER: usize = 20;

/// 同じ列から始まる乱数で作る、`count` 個の場面の行。
fn drawn(operation: impl Strategy<Value = String>, count: usize, framed: impl Fn(&[String]) -> String) -> String {
    let scenes = prop::collection::vec(prop::collection::vec(operation, 1..30), count);
    let scenes = scenes.new_tree(&mut TestRunner::deterministic()).unwrap().current();
    scenes.iter().map(|scene| framed(scene)).collect()
}

/// 記録する行の全て。
fn recorded() -> Vec<String> {
    let mut lines = suites();
    lines.push(drawn(operation(), 200, |scene| format!("@\n{}\n{}", scene.join("\n"), survey())));
    lines.push(drawn(piping(), 60, |scene| format!("@\n331 >8 2048\n5 'a 66 420\n4 5 ^20000 20000\n{}\n", scene.join("\n"))));
    let timed = prop_oneof![3 => operation(), 2 => touching(), 2 => listing()];
    lines.push(drawn(timed, 80, |scene| format!("@\n~\n39 'a 493\n5 '. 65536 0\n331 >8 2048\n{}\n~\n{}", scene.join("\n~\n"), hours())));
    lines.iter().map(|lines| spoken(Abi::Arm64, lines)).collect()
}

/// 行 `lines` への答え `out` の、[`TOGETHER`] 個の場面ごとの値。
fn hashes(lines: &str, out: &str) -> Vec<String> {
    let mut hashes: Vec<u64> = Vec::new();
    let mut starts = (0..TOGETHER).cycle();
    for (line, answer) in lines.lines().zip(out.lines()) {
        if line == "@" && starts.next() == Some(0) {
            hashes.push(0xCBF2_9CE4_8422_2325);
        }
        let hash = hashes.last_mut().unwrap();
        *hash = answer.bytes().chain(*b"\n").fold(*hash, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3));
    }
    hashes.iter().map(|hash| format!("{hash:016x}")).collect()
}

/// 記録と同じ使う人で、sake の Arm64 のファイルの答えが本物の Arm の Linux の通り。
#[test]
fn arm64_files_answer_as_recorded() {
    let mut record = RECORD.lines();
    let header: Vec<&str> = record.next().unwrap().split(' ').collect();
    let ["identity", user, group, "reading", reading] = header[..] else { panic!("記録の始めの行 {header:?}") };
    let identity = Identity { user: user.parse().unwrap(), group: group.parse().unwrap(), process: 2, parent: 1, process_group: 1, session: 1 };
    let reading = if reading == "relative" { Reading::Relative } else { Reading::Always };
    let mut wrong = Vec::new();
    for lines in recorded() {
        let seen = sake(Abi::Arm64, identity, reading, &lines).unwrap();
        assert_eq!((seen.end, seen.out.lines().count()), (Finish::Exited(0), lines.lines().count()));
        let scenes: Vec<&str> = lines.split("@\n").skip(1).collect();
        for (hash, scenes) in hashes(&lines, &seen.out).iter().zip(scenes.chunks(TOGETHER)) {
            if record.next() != Some(hash) {
                wrong.push(scenes.concat());
            }
        }
    }
    assert!(wrong.is_empty(), "{} 組 (場面を実機で動かした答えは、arm64 のジョブの this_arm_machine_is_recorded が見せる):\n{}", wrong.len(), wrong[..wrong.len().min(3)].join("\n"));
    assert_eq!(record.next(), None, "記録を取り直す (このファイルの頭)");
}

/// この機械の Arm の Linux で動かす。
#[cfg(target_arch = "aarch64")]
mod native {
    use super::*;
    use crate::bench::Bench;
    use crate::on_sake::reading;

    /// 記録する行をこの機械で動かし、記録の形で target/tmp/arm64-files.txt に書き、sake の答えと比べる。
    #[test]
    fn this_arm_machine_is_recorded() {
        let bench = Bench::new().unwrap();
        let mut record = String::new();
        let mut wrong = Vec::new();
        for lines in recorded() {
            let (seen, identity) = bench.native(Abi::Arm64, &lines).unwrap();
            let kept = reading().unwrap();
            if record.is_empty() {
                record = format!("identity {} {} reading {}\n", identity.user, identity.group, if kept == Reading::Relative { "relative" } else { "always" });
            }
            record += &hashes(&lines, &seen.out).iter().flat_map(|hash| [hash, "\n"]).collect::<String>();
            wrong.extend(Bench::differences(&lines, &sake(Abi::Arm64, identity, kept, &lines).unwrap(), &seen));
        }
        std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/arm64-files.txt"), record).unwrap();
        assert!(wrong.is_empty(), "{} 件:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n\n"));
    }
}
