//! 性能契約 (crate::contracts) のためにその場で組み立てる実行ファイル。
//!
//! どれも回数 (定数の引数) だけが違う二つの形を対にして動かす。二つの実行の数の差を回数の差で割ると、
//! 翻訳し終えた後の一回ごとの費用になる (起動・翻訳・後始末の費用は両方で同じなので消える)。

use core::num::NonZeroU32;

use sake_testkit::synth::{Arg, Call, Dll, Name, program_after, program_prepared, program_repeated};

/// RAM の繰り返しの回数 (1x の形)。
pub const LOOP: u32 = 4096;
/// API の繰り返しの回数 (1x の形)。
pub const CALLS: u32 = 64;
/// 大きな書き込みのバイト数 (full の形。quarter はその 4 分の 1)。
pub const WRITE: u32 = 1 << 20;

/// 呼び出し一つ。
fn call(function: &'static str, args: &[Arg]) -> Call {
    Call::kernel32(function, args)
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
/// - 後: 上の繰り返しを TIMES 回行い、EAX を終了コードにして ExitProcess を呼ぶ実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn ram_loop<const TIMES: u32>() -> Vec<u8> {
    let mut code = vec![0xB9];
    code.extend_from_slice(&times::<TIMES>().get().to_le_bytes());
    code.extend_from_slice(&[0x89, 0x44, 0x24, 0xF8, 0x8B, 0x54, 0x24, 0xF8, 0x01, 0xC8, 0x01, 0xD0, 0x49, 0x75, 0xF1]);
    program_after(&code, &[], &[])
}

/// x87 の浮動小数点の計算 (整数を読み込み、掛け・割り・足し、double で書いて読み直す) を `TIMES` 回行って終わる
/// 実行ファイル。ゲームの座標や音量の計算でよく出る形。
///
/// ```text
///     fld1
///     fld1
///     faddp st1, st0      ; 2
///     fld1
///     faddp st1, st0      ; 3 (割る数)
///     fldz                ; 和
///     mov ecx, TIMES
/// L:  mov [esp-8], ecx
///     fild dword [esp-8]
///     fmul st0, st0
///     fdiv st0, st2
///     faddp st1, st0
///     fst qword [esp-16]
///     fld qword [esp-16]
///     fstp st0
///     dec ecx
///     jnz L
///     fsqrt
///     fistp dword [esp-8]
///     fstp st0
///     mov eax, [esp-8]
/// ```
///
/// # 契約
/// - 後: 上の計算を TIMES 回行い、和の平方根の整数を終了コードにして ExitProcess を呼ぶ実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn float_loop<const TIMES: u32>() -> Vec<u8> {
    let mut code = vec![0xD9, 0xE8, 0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xEE, 0xB9];
    code.extend_from_slice(&times::<TIMES>().get().to_le_bytes());
    code.extend_from_slice(&[
        0x89, 0x4C, 0x24, 0xF8, // mov [esp-8], ecx
        0xDB, 0x44, 0x24, 0xF8, // fild dword [esp-8]
        0xD8, 0xC8, // fmul st0, st0
        0xD8, 0xF2, // fdiv st0, st2
        0xDE, 0xC1, // faddp st1, st0
        0xDD, 0x54, 0x24, 0xF0, // fst qword [esp-16]
        0xDD, 0x44, 0x24, 0xF0, // fld qword [esp-16]
        0xDD, 0xD8, // fstp st0
        0x49, // dec ecx
        0x75, 0xE5, // jnz L
        0xD9, 0xFA, // fsqrt
        0xDB, 0x5C, 0x24, 0xF8, // fistp dword [esp-8]
        0xDD, 0xD8, // fstp st0
        0x8B, 0x44, 0x24, 0xF8, // mov eax, [esp-8]
    ]);
    program_after(&code, &[], &[])
}

/// [`float_loop`] と同じ計算を SSE2 の倍精度 (スカラー) で `TIMES` 回行って終わる実行ファイル。今の
/// コンパイラが x87 の代わりに出す形。
///
/// ```text
///     mov eax, 3
///     cvtsi2sd xmm2, eax  ; 割る数
///     xorpd xmm1, xmm1    ; 和
///     mov ecx, TIMES
/// L:  cvtsi2sd xmm0, ecx
///     mulsd xmm0, xmm0
///     divsd xmm0, xmm2
///     addsd xmm1, xmm0
///     movsd [esp-16], xmm1
///     movsd xmm1, [esp-16]
///     dec ecx
///     jnz L
///     sqrtsd xmm1, xmm1
///     cvtsd2si eax, xmm1
/// ```
///
/// # 契約
/// - 後: 上の計算を TIMES 回行い、和の平方根の整数 ([`float_loop`] と同じ値) を終了コードにして ExitProcess を呼ぶ実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn sse_loop<const TIMES: u32>() -> Vec<u8> {
    let mut code = vec![0xB8, 3, 0, 0, 0, 0xF2, 0x0F, 0x2A, 0xD0, 0x66, 0x0F, 0x57, 0xC9, 0xB9];
    code.extend_from_slice(&times::<TIMES>().get().to_le_bytes());
    code.extend_from_slice(&[
        0xF2, 0x0F, 0x2A, 0xC1, // cvtsi2sd xmm0, ecx
        0xF2, 0x0F, 0x59, 0xC0, // mulsd xmm0, xmm0
        0xF2, 0x0F, 0x5E, 0xC2, // divsd xmm0, xmm2
        0xF2, 0x0F, 0x58, 0xC8, // addsd xmm1, xmm0
        0xF2, 0x0F, 0x11, 0x4C, 0x24, 0xF0, // movsd [esp-16], xmm1
        0xF2, 0x0F, 0x10, 0x4C, 0x24, 0xF0, // movsd xmm1, [esp-16]
        0x49, // dec ecx
        0x75, 0xE1, // jnz L
        0xF2, 0x0F, 0x51, 0xC9, // sqrtsd xmm1, xmm1
        0xF2, 0x0F, 0x2D, 0xC1, // cvtsd2si eax, xmm1
    ]);
    program_after(&code, &[], &[])
}

/// SSE のパックの単精度 (四つの欄を一度に) の計算を `TIMES` 回行って終わる実行ファイル。四つの欄の式
/// `和 += x / a * a + a` を DIVPS・MULPS・ADDPS・ADDPS で計算し、和を 16 バイトの書き込みと読み直しで運ぶ
/// (1 / 3 は不正確なので、初めの周で MXCSR の PE が立つ)。
///
/// ```text
///     mov eax, 3
///     cvtsi2ss xmm2, eax
///     shufps xmm2, xmm2, 0  ; a = 3.0 を四つの欄に
///     xorps xmm1, xmm1      ; 和
///     mov eax, 1
///     cvtsi2ss xmm3, eax
///     shufps xmm3, xmm3, 0  ; x = 1.0 を四つの欄に
///     mov ecx, TIMES
/// L:  movaps xmm0, xmm3
///     divps xmm0, xmm2
///     mulps xmm0, xmm2
///     addps xmm0, xmm2
///     addps xmm1, xmm0
///     movups [esp-32], xmm1
///     movups xmm1, [esp-32]
///     dec ecx
///     jnz L
///     sqrtps xmm1, xmm1
///     cvtss2si eax, xmm1
/// ```
///
/// # 契約
/// - 後: 上の計算を TIMES 回行い、和 (約 4 * TIMES) の平方根を丸めた整数を終了コードにして ExitProcess を呼ぶ実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn packed_loop<const TIMES: u32>() -> Vec<u8> {
    let mut code = vec![
        0xB8, 3, 0, 0, 0, // mov eax, 3
        0xF3, 0x0F, 0x2A, 0xD0, // cvtsi2ss xmm2, eax
        0x0F, 0xC6, 0xD2, 0x00, // shufps xmm2, xmm2, 0
        0x0F, 0x57, 0xC9, // xorps xmm1, xmm1
        0xB8, 1, 0, 0, 0, // mov eax, 1
        0xF3, 0x0F, 0x2A, 0xD8, // cvtsi2ss xmm3, eax
        0x0F, 0xC6, 0xDB, 0x00, // shufps xmm3, xmm3, 0
        0xB9,
    ];
    code.extend_from_slice(&times::<TIMES>().get().to_le_bytes());
    code.extend_from_slice(&PACKED_BODY);
    code.extend_from_slice(&[
        0x0F, 0x51, 0xC9, // sqrtps xmm1, xmm1
        0xF3, 0x0F, 0x2D, 0xC1, // cvtss2si eax, xmm1
    ]);
    program_after(&code, &[], &[])
}

/// [`packed_loop`] の繰り返しの本体 (生成物の表 `codegen.sse-packed` も同じ列を訳す)。
pub const PACKED_BODY: [u8; 28] = [
    0x0F, 0x28, 0xC3, // movaps xmm0, xmm3
    0x0F, 0x5E, 0xC2, // divps xmm0, xmm2
    0x0F, 0x59, 0xC2, // mulps xmm0, xmm2
    0x0F, 0x58, 0xC2, // addps xmm0, xmm2
    0x0F, 0x58, 0xC8, // addps xmm1, xmm0
    0x0F, 0x11, 0x4C, 0x24, 0xE0, // movups [esp-32], xmm1
    0x0F, 0x10, 0x4C, 0x24, 0xE0, // movups xmm1, [esp-32]
    0x49, // dec ecx
    0x75, 0xE4, // jnz L
];

/// 互換層を通る API (GetVersion と GetACP、翻訳したコードを出て互換層が答える) を `TIMES` 回呼ぶ実行ファイル。
///
/// # 契約
/// - 後: 二つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn gate_loop<const TIMES: u32>() -> Vec<u8> {
    program_repeated(&[call("GetVersion", &[]), call("GetACP", &[])], &[], times::<TIMES>())
}

/// 状態を読むだけの API (GetLastError と GetCurrentThreadId、ゲストの中の kernelbase.dll が答える) を `TIMES` 回呼ぶ
/// 実行ファイル。
///
/// # 契約
/// - 後: 二つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn api_loop<const TIMES: u32>() -> Vec<u8> {
    program_repeated(&[call("GetLastError", &[]), call("GetCurrentThreadId", &[])], &[], times::<TIMES>())
}

/// 列の空のスレッドで、選び方の無い PeekMessageA (PM_REMOVE) を二度ずつ `TIMES` 回呼ぶ実行ファイル。最初の呼び出しが
/// 列を空と確かめた後は、ゲストの中の kernelbase.dll が互換層へ入らずに 0 を返す。
///
/// # 契約
/// - 後: PeekMessageA の呼び出し二つを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn peek_loop<const TIMES: u32>() -> Vec<u8> {
    let peek = Call { dll: Dll::User32, function: "PeekMessageA", args: vec![Arg::Data(0), Arg::Value(0), Arg::Value(0), Arg::Value(0), Arg::Value(1)] };
    program_repeated(&[peek.clone(), peek], &[0; 28], times::<TIMES>())
}

/// クリティカルセクションを一つ初期化し、入って抜ける (EnterCriticalSection と LeaveCriticalSection) のを
/// `TIMES` 回繰り返す実行ファイル。誰も待たないので、どちらも待たずに戻る。
///
/// # 契約
/// - 後: 初期化を一度行い、入って抜けるのを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn section_loop<const TIMES: u32>() -> Vec<u8> {
    program_prepared(
        1,
        &[call("InitializeCriticalSection", &[Arg::Data(0)]), call("EnterCriticalSection", &[Arg::Data(0)]), call("LeaveCriticalSection", &[Arg::Data(0)])],
        &[0; 24],
        times::<TIMES>(),
    )
}

/// 一頁を確保して解放する (VirtualAlloc と VirtualFree) のを `TIMES` 回繰り返す実行ファイル。アドレス空間の
/// 対応が変わっても、コードの頁の対応は変わらないので、翻訳したブロックは捨てない。
///
/// # 契約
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
/// - 後: sake_testkit::synth::writer(SIZE) @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn writer<const SIZE: u32>() -> Vec<u8> {
    sake_testkit::synth::writer(SIZE)
}
