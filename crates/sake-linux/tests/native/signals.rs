//! シグナルの設定と poll と、記述子での読み取り。

use std::process::Command;
use proptest::prelude::*;
use sake_core::exec::Reference;
use sake_testkit::linux;
use crate::{CPU, place};
use crate::program::fixed;
use crate::real::Finish;

/// シグナルの設定と poll の操作の並び (guest/linux/signal.c)。
fn signal_operations() -> impl Strategy<Value = Vec<[u32; 10]>> {
    let signal = prop_oneof![6 => prop::sample::select(vec![11u32, 13]), 3 => 0u32..68, 1 => any::<u32>()];
    let place = || prop_oneof![4 => Just(0u32), 6 => 1u32..3, 1 => 3u32..5];
    let len = || prop_oneof![9 => Just(8u32), 1 => prop::sample::select(vec![0u32, 4, 16, u32::MAX])];
    let word = || prop_oneof![3 => 0u32..3, 2 => any::<u32>(), 1 => prop::sample::select(vec![1u32 << 10, 0x0400_0000, 0x1400_0000, 0x1C00_0004, 1 << 31, 1 << 31 | 1, 1 << 31 | 2])];
    let size = prop_oneof![3 => Just(8192u32), 1 => 2040u32..2056, 1 => any::<u32>()];
    let start = prop_oneof![2 => Just(u32::MAX), 1 => any::<u32>(), 1 => Just(0u32)];
    let descriptor = || prop_oneof![6 => 0u32..3, 1 => 3u32..90, 1 => Just(u32::MAX)];
    let events = || prop_oneof![2 => Just(0u32), 2 => Just(1u32), 2 => Just(4u32), 2 => 0u32..0x1_0000];
    let operation = prop_oneof![
        4 => (signal, place(), place(), [word(), word(), word(), word(), word()], len()).prop_map(|(signal, new, old, [a, b, c, d, e], len)| [0, signal, new, old, a, b, c, d, e, len]),
        3 => (prop_oneof![9 => 0u32..3, 1 => any::<u32>()], place(), place(), word(), word(), len()).prop_map(|(how, new, old, low, high, len)| [1, how, new, old, low, high, 0, 0, 0, len]),
        3 => (place(), place(), start, word(), size).prop_map(|(new, old, start, flags, size)| [2, 0, new, old, start, flags, size, 0, 0, 0]),
        3 => (prop_oneof![8 => 0u32..4, 1 => 1023u32..1027, 1 => any::<u32>()], prop_oneof![9 => Just(0u32), 1 => 3u32..5], (descriptor(), events(), descriptor(), events()), 0u32..3)
            .prop_map(|(count, new, (a, b, c, d), timeout)| [3, count, new, 0, a, b, c, d, 0, timeout]),
        1 => Just([4u32, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..24)
}

/// シグナルの設定の答えと、覚えている中身と、命令の失敗の終わり方が、本物の Linux の通り。
#[test]
fn signal_calls_match_linux() {
    let guest = place(linux::SIGNAL).unwrap();
    proptest!(ProptestConfig::with_cases(400), |(operations in signal_operations())| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guest.native(&[], &input).unwrap();
        let seen = guest.sake(Reference, identity, &[], &input).unwrap();
        // ゲストの関数が処理する失敗は、名前を付けて止まる (数え過ぎれば proptest が失敗する)。
        prop_assume!(!matches!(&seen.end, Finish::Other(what) if what.contains("Handler")));
        prop_assert_eq!(seen, wanted);
    });
}

/// SIGINT を無視する親から起動しても、この機械の答えは既定の処理のもの。
#[test]
fn an_ignored_signal_is_not_inherited() {
    let guest = place(linux::SIGNAL).unwrap();
    let operation = [0u32, 2, 0, 1, 0, 0, 0, 0, 0, 8];
    let input = guest.path.clone() + ".input";
    std::fs::write(&input, operation.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    let fixed = fixed(CPU, &guest.path);
    let output = Command::new("/bin/sh").args(["-c", "trap '' INT; exec \"$@\"", "sh"]).arg(fixed.get_program()).args(fixed.get_args()).stdin(std::fs::File::open(input).unwrap()).output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "answer 00000000\n".to_owned() + &"word 00000000\n".repeat(5));
}

/// 読み終えた入力は HUP、書く端はいつも書け、負の記述子は見ず、開いていない記述子は NVAL。
#[test]
fn polling_matches_linux() {
    let guest = place(linux::SIGNAL).unwrap();
    for (first, events, timeout) in [(0u32, 1u32, u32::MAX), (1, 4, u32::MAX), (1, 0x100, 0), (2, 0xFFFF, 0), (1, 1, 1), (u32::MAX, 0xFFFF, 1), (9, 0, u32::MAX)] {
        let operation = [3u32, 2, 0, 0, first, events, u32::MAX, 0, 0, timeout];
        let input: Vec<u8> = operation.iter().flat_map(|word| word.to_le_bytes()).collect();
        assert_eq!(guest.compare(&[], &input).unwrap().end, Finish::Exited(0));
    }
}

#[test]
fn signals_are_sent_like_linux() {
    let end = place(linux::CAUGHT).unwrap().compare(&["sent"], &[]).unwrap().end;
    assert_eq!(end, Finish::Signaled(16));
}

#[test]
fn signal_descriptors_match_linux() {
    place(linux::PROCESS).unwrap().compare(&["signal_descriptors"], &[]).unwrap();
}

#[test]
fn signal_waits_match_linux() {
    place(linux::PROCESS).unwrap().compare(&["signal_waits"], &[]).unwrap();
}

#[test]
fn process_limits_match_linux() {
    place(linux::PROCESS).unwrap().compare(&["process_limits"], &[]).unwrap();
}

#[test]
fn random_settings_match_linux() {
    // (参照の入力の乱数は決まったバイトなので、uuid が変わるかはここでは比べず、tests/run/random.rs が確かめる)
    let without_freshness = |mut seen: crate::Seen| {
        seen.out = seen.out.replace("fresh changes 0\n", "").replace("fresh changes 1\n", "");
        seen
    };
    place(linux::PROCESS).unwrap().compare_shaped(&["random_settings"], &[], without_freshness).unwrap();
}

#[test]
fn process_values_match_linux() {
    place(linux::PROCESS).unwrap().compare(&["process_values"], &[]).unwrap();
}
