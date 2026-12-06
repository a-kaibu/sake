//! 性能契約 (crate::contracts) のためにその場で組み立てる実行ファイル。
//!
//! どれも回数 (定数の引数) だけが違う二つの形を対にして動かす。二つの実行の数の差を回数の差で割ると、
//! 翻訳し終えた後の一回ごとの費用になる (起動・翻訳・後始末の費用は両方で同じなので消える)。

use core::num::NonZeroU32;

use sake_testkit::synth::{Arg, Call, Name, program_after, program_repeated};

/// RAM の繰り返しの回数 (1x の形)。
pub const LOOP: u32 = 4096;
/// API の繰り返しの回数 (1x の形)。
pub const CALLS: u32 = 64;
/// 大きな書き込みのバイト数 (full の形。quarter はその 4 分の 1)。
pub const WRITE: u32 = 1 << 20;

/// 呼び出し一つ。
fn call(function: &'static str, args: &[Arg]) -> Call {
    Call { function, args: args.to_vec() }
}

/// 回数 `TIMES` (0 なら 1)。
const fn times<const TIMES: u32>() -> NonZeroU32 {
    match NonZeroU32::new(TIMES) {
        Some(times) => times,
        None => NonZeroU32::MIN,
    }
}

/// 何もせずに終わる実行ファイル。その実行の命令の数は、エンジンと実行時を作って実行ファイルを読み、終わるまでの
/// 固定費 (遅延したフラグの関数を作る仕事などを含む)。
///
/// # 契約
/// - 前: なし
/// - 後: EAX (0) を終了コードにして ExitProcess を呼ぶだけの実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn empty() -> Vec<u8> {
    program_after(&[], &[], &[])
}

/// スタックの RAM へ書いて読み直し、足し合わせる繰り返しを `TIMES` 回行って終わる実行ファイル。
///
/// ```text
///     mov ecx, TIMES
/// L:  mov [esp-8], eax
///     mov edx, [esp-8]
///     add eax, ecx
///     add eax, edx
///     dec ecx
///     jnz L
/// ```
///
/// # 契約
/// - 前: なし
/// - 後: 上の繰り返しを TIMES 回行い、EAX を終了コードにして ExitProcess を呼ぶ実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn ram_loop<const TIMES: u32>() -> Vec<u8> {
    let mut code = vec![0xB9];
    code.extend_from_slice(&times::<TIMES>().get().to_le_bytes());
    code.extend_from_slice(&[0x89, 0x44, 0x24, 0xF8, 0x8B, 0x54, 0x24, 0xF8, 0x01, 0xC8, 0x01, 0xD0, 0x49, 0x75, 0xF1]);
    program_after(&code, &[], &[])
}

/// 状態を読むだけの API (GetLastError と GetCurrentThreadId) を `TIMES` 回呼ぶ実行ファイル。
///
/// # 契約
/// - 前: なし
/// - 後: 二つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn api_loop<const TIMES: u32>() -> Vec<u8> {
    program_repeated(&[call("GetLastError", &[]), call("GetCurrentThreadId", &[])], &[], times::<TIMES>())
}

/// 一頁を確保して解放する (VirtualAlloc と VirtualFree) のを `TIMES` 回繰り返す実行ファイル。アドレス空間の
/// 対応が変わっても、コードの頁の対応は変わらないので、翻訳したブロックは捨てない。
///
/// # 契約
/// - 前: なし
/// - 後: 確保と解放を TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn alloc_loop<const TIMES: u32>() -> Vec<u8> {
    program_repeated(
        &[
            call("VirtualAlloc", &[Arg::Value(0), Arg::Value(0x1000), Arg::Value(0x3000), Arg::Value(4)]),
            call("VirtualFree", &[Arg::Result(0), Arg::Value(0), Arg::Value(0x8000)]),
        ],
        &[],
        times::<TIMES>(),
    )
}

/// `C:\written.txt` を作って 16 バイト書いて閉じるのを `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 前: なし
/// - 後: 作る・書く・閉じるを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn write_loop<const TIMES: u32>() -> Vec<u8> {
    program_repeated(
        &[
            call("CreateFileA", &[Arg::Name(Name::Written), Arg::Value(0x4000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(2), Arg::Value(0x80), Arg::Value(0)]),
            call("WriteFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(16), Arg::Data(16), Arg::Value(0)]),
            call("CloseHandle", &[Arg::Result(0)]),
        ],
        b"sake-bench-write",
        times::<TIMES>(),
    )
}

/// `C:\written.txt` を作り、確保した `SIZE` バイトを一度の WriteFile で書いて閉じる実行ファイル。
///
/// # 契約
/// - 前: なし
/// - 後: sake_testkit::synth::writer(SIZE) @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn writer<const SIZE: u32>() -> Vec<u8> {
    sake_testkit::synth::writer(SIZE)
}
