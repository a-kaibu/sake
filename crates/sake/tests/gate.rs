//! 互換層の関数を任意の引数で呼ぶ: 作った実行ファイル ([`sake_testkit::synth`]) で、表の
//! 全ての関数を、即値・データの中の位置・疑似ハンドルなどの引数で順に呼ぶ。どの呼び出しの
//! 列でも、ランタイム内部の障害 ([`End::Broken`]) にならず、資源を残さずに終わることを
//! 確かめる (残れば `Broken::Leak` になる)。fuzz/ の `gate` は同じ入力の読み方で長く探す。

use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::run::{Options, Outcome};
use sake_testkit::synth::{Arg, Call, Dll, Name, from_bytes, program, program_after};
use sake_testkit::HEADLESS_DATA;
use sake_windows::Run;

#[path = "common/signatures.rs"]
mod signatures;

fn execute(exe: &[u8]) -> Outcome {
    let mut host = FakeHost::new(Behavior::default());
    host.add_file("data.txt", HEADLESS_DATA);
    host.run(exe, Options { step_limit: 200_000, ..Options::default() })
}

fn call(function: &'static str, args: &[Arg]) -> Call {
    Call::kernel32(function, args)
}

#[test]
fn a_built_program_calls_functions_in_order() {
    let exe = program(&[call("SetLastError", &[Arg::Value(7)]), call("GetLastError", &[])], &[]);
    assert_eq!(execute(&exe).end, End::Exited { code: 7, exception: None });
}

/// ランタイムの境界の入口は OS の中の番地で、ゲストが壊れた戻り番地などからそこへ飛んでも、内部の障害にしない。
#[test]
fn jumping_into_a_gate_keeps_the_runtime_whole() {
    for gate in 0..8_u32 {
        // mov eax, 入口の番地; jmp eax
        let code: Vec<u8> = core::iter::once(0xB8).chain(0x7FF0_0000_u32.wrapping_add(gate.wrapping_mul(0x10)).to_le_bytes()).chain([0xFF, 0xE0]).collect();
        let outcome = execute(&program_after(&code, &[], &[]));
        assert!(!matches!(outcome.end, End::Broken(_)), "{gate}: {:?}", outcome.end);
    }
}

#[test]
fn a_built_program_passes_addresses_in_its_data() {
    // CreateFileA("data.txt", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL) の後、
    // CloseHandle は開いたハンドルを知らないので、終了コードは CreateFileA の結果ではなく
    // 最後の呼び出し (GetLastError) の結果になる。ファイルが在るので 0。
    let calls = [
        call("SetLastError", &[Arg::Value(5)]),
        call("CreateFileA", &[Arg::Data(0), Arg::Value(0x8000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]),
        call("GetLastError", &[]),
    ];
    let outcome = execute(&program(&calls, b"C:\\data.txt\0"));
    assert_eq!(outcome.end, End::Exited { code: 0, exception: None });
    let missing = execute(&program(&calls, b"C:\\none.txt\0"));
    assert_eq!(missing.end, End::Exited { code: 2, exception: None });
}

#[test]
fn every_function_with_zero_arguments_keeps_the_runtime_whole() {
    for api in sake_windows::SHELF.apis(sake::win::api::Dll::Kernel32) {
        let args = vec![Arg::Value(0); usize::from(api.args)];
        let outcome = execute(&program(&[Call { dll: Dll::Kernel32, function: api.name, args }], &[]));
        assert!(!matches!(outcome.end, End::Broken(_)), "{}: {:?}", api.name, outcome.end);
    }
}

/// 関数がホストから一度に取ってよいバイト数。
const HELD: u64 = 1 << 29;

/// ゲストが渡した長さの分だけホストのメモリを取るのは、その長さが読めるときだけ。
#[test]
fn a_length_the_guest_cannot_back_takes_no_host_memory() {
    let patterns: [fn(usize) -> Arg; 4] = [
        |_| Arg::Value(u32::MAX),
        |at| if at.is_multiple_of(2) { Arg::Data(64) } else { Arg::Value(0x7FFF_FFFF) },
        |at| if at.is_multiple_of(2) { Arg::Value(0x7FFF_FFFF) } else { Arg::Data(64) },
        |at| [Arg::Value(1252), Arg::Value(0), Arg::Data(64)].get(at).copied().unwrap_or(Arg::Value(0x7FFF_FFFF)),
    ];
    for api in sake_windows::SHELF.apis(sake::win::api::Dll::Kernel32) {
        for pattern in patterns {
            let calls = [Call { dll: Dll::Kernel32, function: api.name, args: (0..usize::from(api.args)).map(pattern).collect() }];
            let held = allocation_counter::measure(|| drop(execute(&program(&calls, b"abc")))).bytes_max;
            assert!(held < HELD, "{calls:?}: {held} バイト");
        }
    }
}

/// 作ったハンドルを後の呼び出しへ渡せる: 開いたファイルを読み、閉じ、閉じたものはもう閉じられない。
#[test]
fn a_built_program_passes_a_handle_from_one_call_to_the_next() {
    let open = call("CreateFileA", &[Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
    let read = call("ReadFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(8), Arg::Data(16), Arg::Value(0)]);
    let close = call("CloseHandle", &[Arg::Result(0)]);
    for (calls, code) in [(vec![open.clone(), read.clone()], 1), (vec![open.clone(), read, close.clone()], 1), (vec![open, close.clone(), close], 0)] {
        assert_eq!(execute(&program(&calls, &[])).end, End::Exited { code, exception: None }, "{calls:?}");
    }
    // 名前の表の無いファイルは開けない (GetLastError が ERROR_FILE_NOT_FOUND)。
    let missing = call("CreateFileA", &[Arg::Name(Name::Missing), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
    assert_eq!(execute(&program(&[missing, call("GetLastError", &[])], &[])).end, End::Exited { code: 2, exception: None });
    // まだ行っていない呼び出しの結果は 0。
    assert_eq!(execute(&program(&[call("SetLastError", &[Arg::Result(5)]), call("GetLastError", &[])], &[])).end, End::Exited { code: 0, exception: None });
}

/// fuzz の入力の読み方は、引数の種類の下位 3 ビットで即値・データの位置・小さな値・特別な値・前の結果の
/// どれか・名前・直前の結果を選ぶ。最初の呼び出しには前の結果が無いので 0 になる。
#[test]
fn the_fuzz_reading_picks_every_argument_kind() {
    let mut bytes = vec![2, 0xAA, 0xBB];
    let arg = |bytes: &mut Vec<u8>, kind: u8, value: u32| {
        bytes.push(kind);
        bytes.extend_from_slice(&value.to_le_bytes());
    };
    bytes.push(0);
    arg(&mut bytes, 6, 4);
    bytes.push(0);
    arg(&mut bytes, 0, 4);
    bytes.push(1);
    for kind in [0, 1, 2, 3, 4, 5, 6, 7, 0x0E] {
        arg(&mut bytes, kind, 4);
    }
    let (calls, data) = from_bytes(&bytes, &[("One", 1), ("Nine", 9)]);
    assert_eq!(data, [0xAA, 0xBB]);
    let name = Name::ALL.get(4 % Name::ALL.len()).copied().unwrap_or(Name::Data);
    let want = vec![
        Call::kernel32("One", &[Arg::Value(0)]),
        Call::kernel32("One", &[Arg::Value(4)]),
        Call::kernel32("Nine", &[
            Arg::Value(4),
            Arg::Data(4),
            Arg::Value(4),
            Arg::Value(0xFFFF_FFF6),
            Arg::Result(0),
            Arg::Name(name),
            Arg::Result(1),
            Arg::Result(1),
            Arg::Result(1),
        ]),
    ];
    assert_eq!(calls, want);
}

/// 書けない記録 (実行ファイルの見出し) で RtlUnwind を呼ぶと、ゲストの access violation になる (前はランタイムが
/// 配送の状態を書けずに壊れた。proptest が見つけた列)。
#[test]
fn unwinding_with_a_read_only_record_keeps_the_runtime_whole() {
    let calls = [
        call("VirtualAlloc", &[Arg::Data(1237), Arg::Value(0), Arg::Value(0), Arg::Value(877_784_072)]),
        call("GetModuleHandleA", &[Arg::Result(0)]),
        call("GetLastError", &[]),
        call("RtlUnwind", &[Arg::Value(6), Arg::Name(Name::Missing), Arg::Result(1), Arg::Value(0)]),
    ];
    let outcome = execute(&program(&calls, &[]));
    assert!(!matches!(outcome.end, End::Broken(_)), "{:?}", outcome.end);
}

/// 入れ物の大きさはゲストの渡す値なので、アドレス空間より大きくても、その分のメモリをホストに求めず、書けない頁の access violation になる
/// (fuzz の gate が見つけた列)。
#[test]
fn a_buffer_larger_than_the_memory_stops_at_its_end() {
    let outcome = execute(&program(&[call("GetTempPathW", &[Arg::Value(u32::MAX), Arg::Data(385)])], &[]));
    assert!(matches!(outcome.end, End::Exited { exception: Some(_), .. }), "{:?}", outcome.end);
}

/// 大きさと位置の積が 32 ビットを越える DIB も、読めない画素として止まる (fuzz の pe が見つけた列は大きすぎる幅)。
#[test]
fn pixels_beyond_the_memory_are_not_readable() {
    let gdi = |function: &'static str, args: &[Arg]| Call { dll: Dll::Gdi32, function, args: args.to_vec() };
    let header = |width: u32, height: u32| -> Vec<u8> { [40, width, height, 0x0020_0001, 0, 0, 0, 0, 0, 0].iter().flat_map(|word: &u32| word.to_le_bytes()).collect() };
    let stretch = |width: u32, (xs, ys): (u32, u32), (sw, sh): (u32, u32)| {
        let calls = [
            gdi("CreateCompatibleDC", &[Arg::Value(0)]),
            gdi("CreateDIBSection", &[Arg::Result(0), Arg::Data(0), Arg::Value(0), Arg::Data(200), Arg::Value(0), Arg::Value(0)]),
            gdi("SelectObject", &[Arg::Result(0), Arg::Result(1)]),
            gdi("StretchDIBits", &[Arg::Result(0), Arg::Value(0), Arg::Value(0), Arg::Value(2), Arg::Value(2), Arg::Value(xs), Arg::Value(ys), Arg::Value(sw), Arg::Value(sh), Arg::Data(80), Arg::Data(40), Arg::Value(0), Arg::Value(0x00CC_0020)]),
        ];
        execute(&program(&calls, &[header(2, 2), header(width, 2), vec![0; 124]].concat())).end
    };
    assert!(matches!(stretch(2, (0, 0), (2, 2)), End::Exited { exception: None, .. }), "{:?}", stretch(2, (0, 0), (2, 2)));
    for (width, from, size) in [(0x4000_0001, (0, 0), (2, 2)), (0x3FFF_FFFF, (0, 2), (2, 2)), (2, (u32::MAX, 0), (2, 2)), (2, (0, u32::MAX), (2, 2)), (2, (0, 0), (0x7FFF_FFFF, 2)), (2, (0, 0), (2, 0x7FFF_FFFF))] {
        let end = stretch(width, from, size);
        assert!(matches!(end, End::Unsupported(_)), "{width:#x} {from:?} {size:?}: {end:?}");
    }
}

/// sake の境界の入口は内容の無い予約で塞いである: VirtualQuery は空きと答えず、OS の DLL の関数と同じ、範囲の終わりまで続く
/// 確定した実行できるイメージと答える (guest/vwalk.golden の kernel32.function、guest/apistub.golden)。64 KiB より下も予約で塞ぐが、Windows に合わせて空きと答え、
/// 空きは上の最初の確保 (このプログラムでは 64 KiB の所) まで続く。読むのは MEMORY_BASIC_INFORMATION の欄を InterlockedExchange の
/// 返す前の値で。
#[test]
fn the_ranges_of_the_runtime_answer_virtual_query() {
    let query = |addr: u32, field: u32| {
        let calls = [
            call("VirtualQuery", &[Arg::Value(addr), Arg::Data(0), Arg::Value(28)]),
            call("InterlockedExchange", &[Arg::Data(field), Arg::Value(0)]),
        ];
        execute(&program(&calls, &[0; 28])).end
    };
    for (addr, size) in [(0x7FF0_0000, 0x1_0000), (0x7FF0_0010, 0x1_0000), (0x7FF0_F000, 0x1000)] {
        for (field, value) in [(0, addr & !0xFFF), (4, 0x7FF0_0000), (8, 0x80), (12, size), (16, 0x1000), (20, 0x20), (24, 0x100_0000)] {
            assert_eq!(query(addr, field), End::Exited { code: value, exception: None }, "{addr:#x} の欄 {field}");
        }
    }
    for (field, value) in [(16, 0x1_0000), (12, 0x1_0000)] {
        assert_eq!(query(0, field), End::Exited { code: value, exception: None }, "欄 {field}");
    }
}

/// 作る・使う・閉じるの列: 作る呼び出しの後に、その結果を使う呼び出しと閉じる呼び出しを並べる。
fn lifecycles() -> impl Strategy<Value = Vec<Call>> {
    let access = prop_oneof![Just(0x8000_0000u32), Just(0x4000_0000), Just(0xC000_0000), Just(0)];
    let create = (proptest::sample::select(Name::ALL.to_vec()), access, 0u32..6).prop_map(|(name, access, how)| {
        call("CreateFileA", &[Arg::Name(name), Arg::Value(access), Arg::Value(1), Arg::Value(0), Arg::Value(how), Arg::Value(0), Arg::Value(0)])
    });
    let event = (0u32..2, 0u32..2).prop_map(|(manual, initial)| call("CreateEventA", &[Arg::Value(0), Arg::Value(manual), Arg::Value(initial), Arg::Value(0)]));
    let object = prop_oneof![create, event];
    let uses = proptest::collection::vec((0usize..6, 0u32..64, 0u32..32), 0..6);
    proptest::collection::vec((object, uses, 0usize..3), 1..5).prop_map(|objects| {
        let mut calls = Vec::new();
        for (create, uses, closes) in objects {
            let handle = Arg::Result(calls.len());
            calls.push(create);
            for (kind, offset, len) in uses {
                calls.push(match kind {
                    0 => call("ReadFile", &[handle, Arg::Data(offset), Arg::Value(len), Arg::Data(0x800), Arg::Value(0)]),
                    1 => call("WriteFile", &[handle, Arg::Data(offset), Arg::Value(len), Arg::Data(0x800), Arg::Value(0)]),
                    2 => call("SetEvent", &[handle]),
                    3 => call("WaitForSingleObject", &[handle, Arg::Value(len)]),
                    4 => call("GetExitCodeThread", &[handle, Arg::Data(0x800)]),
                    _ => call("GetLastError", &[]),
                });
            }
            for _ in 0..closes {
                calls.push(call("CloseHandle", &[handle]));
            }
        }
        calls
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 作ったハンドルを使い、閉じ (閉じないことも、二度閉じることもある) る列でも、ランタイムは
    /// 壊れず、資源を残さない。
    #[test]
    fn handle_lifecycles_keep_the_runtime_whole(calls in lifecycles()) {
        let outcome = execute(&program(&calls, b"some bytes to write"));
        prop_assert!(!matches!(outcome.end, End::Broken(_) | End::BadImage(_)), "{calls:?}: {:?}", outcome.end);
    }

    /// 任意の呼び出しの列でも、ランタイムは壊れず、資源を残さない。
    #[test]
    fn any_calls_keep_the_runtime_whole(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let (calls, data) = from_bytes(&bytes, &signatures::kernel32());
        let outcome = execute(&program(&calls, &data));
        prop_assert!(!matches!(outcome.end, End::Broken(_)), "{calls:?}: {:?}", outcome.end);
        prop_assert!(!matches!(outcome.end, End::BadImage(_)), "{calls:?}: {:?}", outcome.end);
    }
}
