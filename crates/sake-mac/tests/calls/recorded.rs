//! macOS 26 の記録の列を順に行い、答えを比べる。

use sake_mac::end::End;
use sake_ordered::BTreeMap;

use crate::common::files;
use crate::guest::{Guest, Parts};

const SUITES: [&str; 6] = [
    include_str!("../../../sake-files/tests/macos/open.txt"),
    include_str!("../../../sake-files/tests/macos/names.txt"),
    include_str!("../../../sake-files/tests/macos/descriptors.txt"),
    include_str!("../../../sake-files/tests/macos/rights.txt"),
    include_str!("../../../sake-files/tests/macos/programs.txt"),
    include_str!("../macos/terminal.txt"),
];

/// 記録の一行の、操作と答え。`stat` の答えの形は、時刻を持つファイルの層で確かめるので飛ばす。
fn recorded(line: &str) -> Option<(&str, Vec<&str>, &str)> {
    let (operation, expected) = line.split_once(" = ").unwrap();
    let words: Vec<&str> = operation.split_ascii_whitespace().collect();
    (!words[0].ends_with("stat")).then_some((operation, words, expected))
}

#[test]
fn every_call_answers_as_macos_did() {
    let (mut cases, mut wrong) = (0, Vec::new());
    for suite in SUITES {
        let (mut guest, mut case) = (Guest::new(), "");
        for line in suite.lines() {
            if let Some(name) = line.strip_prefix("case ") {
                // (アドレス空間は使い回し、ファイルと記述子だけを新しくする)
                guest.files = files();
                case = name;
                cases += 1;
                continue;
            }
            let Some((operation, words, expected)) = recorded(line) else { continue };
            let answer = guest.line(&words);
            if answer != expected {
                wrong.push(format!("{case}: {operation}: {answer} (macOS は {expected})"));
            }
        }
    }
    assert_eq!(cases, 14_513);
    assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

#[test]
fn memory_answers_as_macos_did() {
    let (mut whole, mut stopped, mut wrong) = (0, BTreeMap::new(), Vec::new());
    for case in include_str!("../macos/memory.txt").split("case ").skip(1) {
        let (name, lines) = case.split_once('\n').unwrap();
        let mut guest = Guest::new();
        let mut end = None;
        for line in lines.lines() {
            let Some((operation, words, expected)) = recorded(line) else { continue };
            match guest.memory_line(&words) {
                Ok(answer) if answer == expected => {}
                Ok(answer) => wrong.push(format!("{name}: {operation}: {answer} (macOS は {expected})")),
                Err(why) => {
                    end = Some(why);
                    break;
                }
            }
        }
        match end {
            None => whole += 1,
            Some(End::Unsupported(why)) => *stopped.entry(format!("{why:?}")).or_insert(0) += 1,
            Some(end) => wrong.push(format!("{name}: {end:?}")),
        }
    }
    assert!(wrong.is_empty(), "{} 件: {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    // 他は、コードの署名に当たる所まで比べた
    assert_eq!((whole, stopped), (2438, BTreeMap::from([("Use(74, Signing)".to_owned(), 6)])));
}

/// 組の行を順に行い、比べた数と、違った行を返す。
fn standard_suite(guest: &mut Guest, suite: &'static str) -> (usize, Vec<String>) {
    let (mut compared, mut wrong) = (0_usize, Vec::new());
    for line in suite.lines() {
        if let Some(part) = line.strip_prefix("feed ") {
            guest.input.feed(part.as_bytes());
            continue;
        }
        if line.starts_with("case ") {
            continue;
        }
        let (operation, expected) = line.split_once(" = ").unwrap();
        let words: Vec<&str> = operation.split_ascii_whitespace().collect();
        compared = compared.saturating_add(1);
        let answer = guest.standard_line(&words);
        if answer != expected {
            wrong.push(format!("{operation}: {answer} (macOS は {expected})"));
        }
    }
    (compared, wrong)
}

/// kikizake の組 stdin: 分かれて届く標準入力への呼び出しは、macOS と同じ答え。
#[test]
fn standard_input_is_read_as_on_macos() {
    let mut guest = Guest::new();
    guest.input = Parts::new(&[]);
    assert_eq!(standard_suite(&mut guest, include_str!("../macos/stdin.txt")), (26, Vec::new()));
}

/// kikizake の組 output: 標準出力と標準エラー出力への呼び出しは、macOS と同じ答え。
#[test]
fn standard_output_answers_as_on_macos() {
    assert_eq!(standard_suite(&mut Guest::new(), include_str!("../macos/output.txt")), (15, Vec::new()));
}
