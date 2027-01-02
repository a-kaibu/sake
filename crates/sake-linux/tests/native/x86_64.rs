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

use super::on_sake::Seen;
use super::programs::{Dynamic, Guests};
use super::comparing::unbuilt;
use super::real::{Finish, Tried};
use super::{Placed, compile_for, older_than_6_19, place, shuffled};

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
        self.on(X64::new(&mut executor), identity, arguments, input)
    }

    /// 三つの結果が同じことを確かめ、その結果を返す。
    pub(super) fn compare64(&self, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        self.compare64_shaped(arguments, input, |seen| seen)
    }

    /// [`Self::compare64`] と同じだが、比べる前に三つの結果を `shape` で整える。
    fn compare64_shaped(&self, arguments: &[&str], input: &[u8], shape: impl Fn(Seen) -> Seen) -> Tried<Seen> {
        let (wanted, identity) = self.native_as(CPU, arguments, input)?;
        let wanted = shape(wanted);
        if unbuilt(arguments, &wanted) {
            return Ok(wanted);
        }
        assert_eq!(shape(self.sake64(Reference, identity, arguments, input)?), wanted, "参照実行器 {arguments:?}");
        assert_eq!(shape(self.sake64(jit()?, identity, arguments, input)?), wanted, "翻訳した実行器 {arguments:?}");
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
    for name in [
        "write-over-end", "write-short-over-end", "write-nowhere", "write-nothing-nowhere", "write-input", "write-closed",
        "writev", "writev-over-end", "writev-none", "writev-many", "writev-negative-count", "writev-negative-len", "writev-nowhere", "writev-closed",
        "readv-output", "readv", "read-over-end", "read-short-over-end", "read-nowhere", "read-nothing-nowhere", "read-output", "read-to-end",
        "write-to-last", "write-tagged", "write-wrapping", "read-tagged", "read-wrapping", "uname-tagged",
    ] {
        transfer.compare64(&[name], &input()).unwrap();
    }
}

/// 転送の試験の標準入力。
fn input() -> Vec<u8> {
    (0..20_000u32).flat_map(|n| n.wrapping_mul(31).to_le_bytes()).take(50_000).collect()
}

/// この機械の Linux が 5 段のページ表を使うか。使う機械では利用者の番地が 56 ビットまであり、47 ビットの終わりを越える呼び出しの答えが違う。
/// sake の利用者の番地は 4 段の 47 ビット。
fn five_levels() -> Tried<bool> {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")?;
    Ok(cpu.lines().find(|line| line.starts_with("flags")).is_some_and(|flags| flags.split_whitespace().any(|flag| flag == "la57")))
}

/// 利用者の番地の終わりに当たる呼び出しは、4 段のページ表の Linux の答え。4 段の機械では本物とも比べる。
#[test]
fn x86_64_the_end_of_the_addresses_is_the_one_of_four_level_linux() {
    let transfer = place(guests::TRANSFER).unwrap();
    let memory = place(guests::MEMORY).unwrap();
    let (input, five) = (input(), five_levels().unwrap());
    let identity = transfer.native_as(CPU, &["write-closed"], &input).unwrap().1;
    // munmap の終わりが利用者の番地を越える。
    let unmapping: Vec<u8> = [1, 0x7FFF_FFFF_E000, 4097, 0, 0, 0].iter().flat_map(|word: &u64| word.to_le_bytes()).collect();
    let calls: [(&Placed, &[&str], &[u8], &str); 13] = [
        (&transfer, &["write-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["write-nothing-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["read-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["read-nothing-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["writev-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["writev-past-alone"], &input, "answer fffffffffffffff2"),
        (&transfer, &["writev-long-alone"], &input, "answer fffffffffffffff2"),
        (&transfer, &["writev-long"], &input, "answer fffffffffffffff2"),
        (&transfer, &["readv-past"], &input, "answer 0000000000000005"),
        (&transfer, &["random-past"], &input, "answer fffffffffffffff2"),
        (&transfer, &["random-wrapping"], &input, "answer fffffffffffffff2"),
        (&transfer, &["uname-past"], &input, "answer fffffffffffffff2"),
        (&memory, &[], &unmapping, "answer ffffffffffffffea"),
    ];
    for (guest, arguments, input, wanted) in calls {
        let seen = guest.sake64(Reference, identity, arguments, input).unwrap();
        assert_eq!(seen.out.lines().find(|line| line.starts_with("answer")), Some(wanted), "{arguments:?}");
        if !five {
            assert_eq!(guest.compare64(arguments, input).unwrap(), seen, "{arguments:?}");
        }
    }
}

/// メモリの操作の並び (guest/linux/memory.c)。引数は語 (8 バイト)。番地は、互いに重なりやすい所を選ぶ。
fn operations(five: bool) -> impl Strategy<Value = Vec<[u64; 6]>> {
    let page = u64::from(sake_mem::guest::PAGE);
    let address = prop_oneof![
        6 => (0u64..24).prop_map(move |at| page.strict_mul(at).strict_add(0x5000_0000)),
        4 => (1u64..40).prop_map(move |at| 0x7FFF_F7FF_F000_u64.strict_sub(at.strict_mul(page))),
        1 => Just(0),
        // (利用者の番地の終わりの付近は、5 段の機械では比べない)
        1 => prop::sample::select(if five { vec![0x1000, 0xF000, 0x1_0000, 0x5000_0123] } else { vec![0x1000, 0xF000, 0x1_0000, 0x5000_0123, 0x7FFF_FFFF_E000, 0x7FFF_FFFF_F000, 0x8000_0000_0000, u64::MAX] }),
    ];
    // 5 段の機械では、高い番地からの長さが 4 段の番地の終わりを跨がない長さにする (跨ぐと本物だけがその範囲を扱える)。
    let len = prop_oneof![6 => 1u64..0x6000, 4 => (1u64..8).prop_map(move |count| count.strict_mul(page)), 1 => Just(0), 1 => prop::sample::select(if five { vec![0x0700_0000, u64::MAX] } else { vec![0x7000_0000, 0x7FFF_FFFF_F000, u64::MAX] })];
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
    let five = five_levels().unwrap();
    proptest!(ProptestConfig::with_cases(300), |(operations in operations(five), which in 0usize..2)| {
        let input: Vec<u8> = operations.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        let (wanted, identity) = guests[which].native_as(CPU, &[], &input).unwrap();
        let seen = guests[which].sake64(Reference, identity, &[], &input).unwrap();
        prop_assert_eq!(seen, wanted);
    });
}

#[test]
fn x86_64_handlers_run_like_linux() {
    let caught = place(guests::CAUGHT).unwrap();
    for scene in ["segmentation", "outside", "arithmetic", "state", "redzone", "nested", "pipe", "overflow", "bare", "broken", "ended", "interrupted", "sent", "threads", "thread_signals", "thread_ends", "futex", "robust", "timers", "posix", "vsyscall", "segments", "system", "far"] {
        caught.compare64(&[scene], &[]).unwrap();
    }
}

#[test]
fn x86_64_dynamic_programs_start_like_linux() {
    let dynamic = Dynamic::place(&Guests { loader: guests::LOADER, dynamic: guests::DYNAMIC, still: guests::STATIC_PIE }).unwrap();
    assert_eq!(dynamic.placed.compare64(&[], b"").unwrap().end, Finish::Exited(42));
    for next in [&dynamic.good, &dynamic.still] {
        dynamic.placed.compare64(&[&dynamic.missing, &dynamic.directory, &dynamic.unreadable, next], b"").unwrap();
    }
}

/// seccomp の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_seccomp_behaves_like_linux() {
    let guest = place(guests::SECCOMP).unwrap();
    for scene in super::seccomp::SCENES {
        guest.compare64(&[scene], &[]).unwrap();
    }
}

/// ptrace の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_ptrace_behaves_like_linux() {
    let guest = place(guests::PTRACE).unwrap();
    for scene in super::ptrace::SCENES.into_iter().chain(["wide"]) {
        guest.compare64(&[scene], &[]).unwrap();
    }
    // 番地の終わりは、4 段の Linux の答えを sake が持つ。
    if five_levels().unwrap() {
        let identity = guest.native_as(CPU, &["errors"], &[]).unwrap().1;
        let seen = guest.sake64(Reference, identity, &["edge"], &[]).unwrap();
        assert!(seen.out.contains("fs edge -5\n") && seen.out.contains("gs edge -5\n"), "{}", seen.out);
    } else {
        guest.compare64(&["edge"], &[]).unwrap();
    }
}

/// ハードウェアのブレークポイントと監視点の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_watchpoints_behave_like_linux() {
    let guest = place(guests::WATCHPOINT).unwrap();
    for scene in super::watchpoint::SCENES {
        guest.compare64_shaped(&[scene], &[], |seen| super::watchpoint::on_this_cpu(scene, seen)).unwrap();
    }
}

/// `/proc/<番号>/mem` の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_proc_memory_behaves_like_linux() {
    let guest = place(guests::PROC_MEMORY).unwrap();
    for scene in super::procmem::SCENES {
        guest.compare64(&[scene], &[]).unwrap();
    }
}

/// `O_ASYNC` の知らせの場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_asynchronous_signals_match_linux() {
    let guest = place(guests::ASYNC_SIGNALS).unwrap();
    for scene in super::sigio::SCENES {
        guest.compare64(&[scene], &[]).unwrap();
    }
}

/// `smaps` の場面を、64 ビットのプロセスと x86-64 の機械で比べる。
#[test]
fn x86_64_smaps_match_linux() {
    let guest = place(guests::SIZED_MAPS).unwrap();
    for scene in super::smaps::SCENES {
        guest.compare64(&[scene], &[]).unwrap();
    }
}
