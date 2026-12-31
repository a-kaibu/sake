//! x86-64 の本物の Linux との照合: 親のモジュールと同じ比べ方を、64 ビットのプロセスと x86-64 の機械でする。

use proptest::prelude::*;
use sake_core::exec::{Reference, WideExecutor};
use sake_jit::WideJit;
use sake_linux::machine::X64;
use sake_linux::stack::Identity;
use sake_testkit::linux::x64 as guests;
use sake_wasm::dispatch::Limits as Blocks;
use sake_wasm::wide::dispatch::{Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;
use sake_x64::Cpu;
use sake_x64::exec::Exit;

use super::on_sake::{Seen, Start, on, reading};
use super::real::{Finish, Tried};
use super::{ENVIRONMENT, Placed, STEPS, compile_for, older_than_6_19, place, shuffled};

/// setarch の名乗る CPU の名前。
const CPU: &str = "x86_64";

/// 翻訳する実行器。
fn jit() -> Tried<WideJit<sake_ssa::x64::X64, Wasmi<sake_ssa::x64::X64>>> {
    let wasmi = Wasmi::new().map_err(|failure| format!("{failure:?}"))?;
    Ok(WideJit(WideTranslator::new(wasmi, Profile::OPTIMIZING, Blocks::DEFAULT)))
}

impl Placed {
    /// x86-64 の sake で動かした結果。
    fn sake64<X: WideExecutor<Cpu, Exit = Exit>>(&self, mut executor: X, identity: Identity, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        on(X64::new(&mut executor), &Start { path: &self.path, exe: &self.exe, arguments, environment: &ENVIRONMENT, identity, input, libraries: &[] }, reading()?, STEPS)
    }

    /// 三つの結果が同じことを確かめ、その結果を返す。
    fn compare64(&self, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        let (wanted, identity) = self.native_as(CPU, arguments, input)?;
        assert_eq!(self.sake64(Reference, identity, arguments, input)?, wanted, "参照実行器 {arguments:?}");
        assert_eq!(self.sake64(jit()?, identity, arguments, input)?, wanted, "翻訳した実行器 {arguments:?}");
        Ok(wanted)
    }
}

#[test]
fn x86_64_rust_commands_match_linux() {
    let command = compile_for("x86_64-unknown-linux-musl", "runtime").unwrap();
    let lines = shuffled(2_000);
    let seen = command.compare64(&["one", "", "とても長い引数"], lines.as_bytes()).unwrap();
    assert_eq!((seen.end, seen.out.ends_with("捕まえた true\n")), (Finish::Exited(7), true), "{}", seen.out);
}

#[test]
fn x86_64_programs_match_linux() {
    let echo = place(guests::ECHO).unwrap();
    assert_eq!(echo.compare64(&["hello", "", "sake  linux", "日本語"], &[]).unwrap().out, "hello  sake  linux 日本語\n");
    let cat = place(guests::CAT).unwrap();
    let text: Vec<u8> = (0..60_000u32).flat_map(u32::to_le_bytes).collect();
    cat.compare64(&[], &text).unwrap();
    let sort = place(guests::SORT).unwrap();
    let lines = shuffled(20_000) + "\n";
    sort.compare64(&[], lines.as_bytes()).unwrap();
}

#[test]
fn x86_64_first_stack_is_the_one_linux_makes() {
    let stack = place(guests::STACK).unwrap();
    for arguments in [&[][..], &["one"], &["one", "", "three", "とても長い引数"]] {
        assert_eq!(stack.compare64(arguments, &[]).unwrap().end, Finish::Exited(0x12C & 0xFF));
    }
}

#[test]
fn x86_64_startup_calls_match_linux() {
    place(guests::STARTUP).unwrap().compare64(&[], &[]).unwrap();
}

#[test]
fn x86_64_runtime_calls_match_linux() {
    let guest = place(guests::RUNTIME).unwrap();
    guest.compare64(&[], &[]).unwrap();
    // (6.19 からの Linux は EFAULT を返す。sake はそれより前の版を名乗る)
    if older_than_6_19().unwrap() {
        guest.compare64(&["unwritable"], &[]).unwrap();
    }
}

#[test]
fn x86_64_faults_end_with_the_same_signal_as_linux() {
    for exe in [guests::FAULT] {
        let guest = place(exe).unwrap();
        for name in [
            "read-null", "write-constant", "run-stack", "divide", "divide-overflow", "undefined", "breakpoint", "int-3", "int-4", "int-81", "halt", "float-divide",
            "deep", "endless", "far-below-stack", "beyond-stack-limit", "call-into-growth", "exit", "nothing",
        ] {
            guest.compare64(&[name], &[]).unwrap();
        }
    }
}

#[test]
fn x86_64_transfers_fail_and_stop_where_linux_does() {
    let transfer = place(guests::TRANSFER).unwrap();
    let input: Vec<u8> = (0..20_000u32).flat_map(|n| (n * 31).to_le_bytes()).take(50_000).collect();
    for name in [
        "write-over-end", "write-short-over-end", "write-nowhere", "write-nothing-nowhere", "write-input", "write-closed",
        "writev", "writev-over-end", "writev-none", "writev-many", "writev-negative-count", "writev-negative-len", "writev-nowhere", "writev-closed",
        "readv-output", "readv", "read-over-end", "read-short-over-end", "read-nowhere", "read-nothing-nowhere", "read-output", "read-to-end",
        "write-past", "write-nothing-past", "write-to-last", "write-tagged", "write-wrapping", "read-past", "read-nothing-past", "read-tagged", "read-wrapping",
        "writev-past", "writev-past-alone", "writev-long-alone", "writev-long", "readv-past", "random-past", "random-wrapping", "uname-past", "uname-tagged",
    ] {
        transfer.compare64(&[name], &input).unwrap();
    }
}

/// メモリの操作の並び (guest/linux/memory.c)。引数は語 (8 バイト)。番地は、互いに重なりやすい所を選ぶ。
fn operations() -> impl Strategy<Value = Vec<[u64; 6]>> {
    let page = u64::from(sake_mem::guest::PAGE);
    let address = prop_oneof![
        6 => (0u64..24).prop_map(move |at| page.strict_mul(at).strict_add(0x5000_0000)),
        4 => (1u64..40).prop_map(move |at| 0x7FFF_F7FF_F000_u64.strict_sub(at.strict_mul(page))),
        1 => Just(0),
        1 => prop::sample::select(vec![0x1000, 0xF000, 0x1_0000, 0x5000_0123, 0x7FFF_FFFF_E000, 0x7FFF_FFFF_F000, 0x8000_0000_0000, u64::MAX]),
    ];
    let len = prop_oneof![6 => 1u64..0x6000, 4 => (1u64..8).prop_map(move |count| count.strict_mul(page)), 1 => Just(0), 1 => prop::sample::select(vec![0x7000_0000, 0x7FFF_FFFF_F000, u64::MAX])];
    let bits = prop_oneof![8 => 0u64..8, 1 => 8u64..32].prop_map(|bits| if bits & 7 == 4 { bits | 1 } else { bits });
    let flags = prop_oneof![6 => Just(0x22u64), 2 => Just(0x21), 4 => Just(0x32), 3 => Just(0x10_0022), 1 => prop::sample::select(vec![0x20, 0x23, 0x2F, 0x30, 0x2, 0x1, 0x12, 0x4022, 0x8022, 0x2_0022])];
    let file = prop_oneof![6 => Just(u64::MAX), 1 => 0u64..4];
    /// ゲストの置かれる番地 (リンクの既定) と、実行ファイルの終わり。
    const IMAGE: u64 = 0x0020_0000;
    let end = page.strict_mul(4).strict_add(IMAGE);
    let replaces = move |at: u64, len: u64, flags: u64| flags & 0x10 != 0 && at < end && at.saturating_add(len) > IMAGE;
    let operation = prop_oneof![
        5 => (address.clone(), len.clone(), bits.clone(), flags, file).prop_map(move |(at, len, bits, flags, file)| {
            let anonymous = flags & 0x20 != 0;
            let flags = if !anonymous && flags & 0xF == 3 { flags & !1 } else { flags };
            let flags = if replaces(at, len, flags) { flags & !0x10 } else { flags };
            [0, at, len, if anonymous { bits } else { bits & !4 }, flags, file]
        }),
        3 => (address.clone(), len.clone()).prop_map(|(at, len)| [1, at & !0xFFF | at & 0x100, len, 0, 0, 0]),
        3 => (address.clone(), len, bits).prop_map(|(at, len, bits)| [2, at, len, bits, 0, 0]),
        2 => prop_oneof![9 => 0u64..0x8000, 1 => any::<u64>()].prop_map(|by| [3, by, 0, 0, 0, 0]),
        3 => address.clone().prop_map(|at| [4, at, 0, 0, 0, 0]),
        3 => address.prop_map(move |at| [if (IMAGE..end).contains(&at) { 4 } else { 5 }, at, 0, 0, 0, 0]),
    ];
    prop::collection::vec(operation, 1..64)
}

#[test]
fn x86_64_memory_calls_match_linux() {
    let guests = [place(guests::MEMORY).unwrap(), place(guests::MEMORY_UNMARKED).unwrap()];
    proptest!(ProptestConfig::with_cases(300), |(operations in operations(), which in 0usize..2)| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guests[which].native_as(CPU, &[], &input).unwrap();
        let seen = guests[which].sake64(Reference, identity, &[], &input).unwrap();
        prop_assert_eq!(seen, wanted);
    });
}
