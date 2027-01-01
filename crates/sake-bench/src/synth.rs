//! 性能契約 (crate::contracts) のためにその場で組み立てる実行ファイル。
//!
//! どれも回数 (定数の引数) だけが違う二つの形を対にして動かす。二つの実行の数の差を回数の差で割ると、
//! 翻訳し終えた後の一回ごとの費用になる (起動・翻訳・後始末の費用は両方で同じなので消える)。

use core::num::NonZeroU32;

use sake_testkit::synth::{Arg, Call, Dll, Name, program_after, program_prepared, program_repeated};
mod loops;
pub use loops::{ram_loop, float_loop, sse_loop, packed_loop, PACKED_BODY};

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

/// 毎フレームの入力とメッセージの処理 (GetCursorPos、自分のスレッドへ投稿して GetMessageA・DispatchMessageA で
/// 受け取る、対象の無い MsgWaitForMultipleObjects) を `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: これらの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn message_loop<const TIMES: u32>() -> Vec<u8> {
    let user = |function, args: &[Arg]| Call { dll: Dll::User32, function, args: args.to_vec() };
    let zero = Arg::Value(0);
    program_prepared(
        1,
        &[
            call("GetCurrentThreadId", &[]),
            user("GetCursorPos", &[Arg::Data(0)]),
            user("PostThreadMessageA", &[Arg::Result(0), Arg::Value(0x400), zero, zero]),
            user("GetMessageA", &[Arg::Data(0), zero, zero, zero]),
            user("DispatchMessageA", &[Arg::Data(0)]),
            user("MsgWaitForMultipleObjects", &[zero, zero, zero, zero, Arg::Value(0xFF)]),
        ],
        &[0; 28],
        times::<TIMES>(),
    )
}

/// 16x16 のメモリの面を一度だけ作り、8x8 の BitBlt と PatBlt を `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 面を作って選ぶのを一度行い、二つの描画を TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn blit_loop<const TIMES: u32>() -> Vec<u8> {
    let gdi = |function, args: &[Arg]| Call { dll: Dll::Gdi32, function, args: args.to_vec() };
    let (zero, side, half) = (Arg::Value(0), Arg::Value(16), Arg::Value(8));
    program_prepared(
        3,
        &[
            gdi("CreateCompatibleDC", &[zero]),
            gdi("CreateBitmap", &[side, side, Arg::Value(1), Arg::Value(32), zero]),
            gdi("SelectObject", &[Arg::Result(0), Arg::Result(1)]),
            gdi("BitBlt", &[Arg::Result(0), zero, zero, half, half, Arg::Result(0), half, half, Arg::Value(0x00CC_0020)]),
            gdi("PatBlt", &[Arg::Result(0), zero, zero, half, half, Arg::Value(0x42)]),
        ],
        &[],
        times::<TIMES>(),
    )
}

/// `C:\data.txt` を一度だけ開き、位置を先頭に戻して 16 バイト読むのを `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 開くのを一度行い、SetFilePointer と ReadFile を TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn read_loop<const TIMES: u32>() -> Vec<u8> {
    let zero = Arg::Value(0);
    program_prepared(
        1,
        &[
            call("CreateFileA", &[Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(1), zero, Arg::Value(3), Arg::Value(0x80), zero]),
            call("SetFilePointer", &[Arg::Result(0), zero, zero, zero]),
            call("ReadFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(16), Arg::Data(32), zero]),
        ],
        &[0; 40],
        times::<TIMES>(),
    )
}

/// `C:\\*.txt` を名前の型で探し、次を一度調べて閉じるのを `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 三つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn find_loop<const TIMES: u32>() -> Vec<u8> {
    // 名前の型と、その後ろに 320 バイトの WIN32_FIND_DATAA。
    const DATA: [u8; 336] = {
        let mut data = [0; 336];
        let name = *b"C:\\*.txt";
        let mut at = 0;
        while at < name.len() {
            data[at] = name[at];
            at += 1;
        }
        data
    };
    program_prepared(
        0,
        &[
            call("FindFirstFileA", &[Arg::Data(0), Arg::Data(16)]),
            call("FindNextFileA", &[Arg::Result(0), Arg::Data(16)]),
            call("FindClose", &[Arg::Result(0)]),
        ],
        &DATA,
        times::<TIMES>(),
    )
}

/// 読み込み済みの DLL を名前で調べ、その関数の番地を調べるのを `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 二つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn module_loop<const TIMES: u32>() -> Vec<u8> {
    program_prepared(
        0,
        &[call("GetModuleHandleA", &[Arg::Data(0)]), call("GetProcAddress", &[Arg::Result(0), Arg::Data(16)])],
        b"KERNEL32\0\0\0\0\0\0\0\0Sleep\0",
        times::<TIMES>(),
    )
}

/// `C:\data.txt` の属性を調べ、開いて閉じるのを `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 三つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn open_loop<const TIMES: u32>() -> Vec<u8> {
    let zero = Arg::Value(0);
    program_prepared(
        0,
        &[
            call("GetFileAttributesA", &[Arg::Name(Name::Data)]),
            call("CreateFileA", &[Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(1), zero, Arg::Value(3), Arg::Value(0x80), zero]),
            call("CloseHandle", &[Arg::Result(1)]),
        ],
        &[],
        times::<TIMES>(),
    )
}

/// 文字列の処理 (MultiByteToWideChar・WideCharToMultiByte・CompareStringA・wvsprintfA) を `TIMES` 回繰り返す実行ファイル。
///
/// # 契約
/// - 後: 四つの API の呼び出しを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn convert_loop<const TIMES: u32>() -> Vec<u8> {
    const END: Arg = Arg::Value(0xFFFF_FFFF);
    program_repeated(
        &[
            call("MultiByteToWideChar", &[Arg::Value(0), Arg::Value(0), Arg::Data(0), END, Arg::Data(64), Arg::Value(32)]),
            call("WideCharToMultiByte", &[Arg::Value(0), Arg::Value(0), Arg::Data(64), END, Arg::Data(128), Arg::Value(32), Arg::Value(0), Arg::Value(0)]),
            call("CompareStringA", &[Arg::Value(0x400), Arg::Value(0), Arg::Data(0), END, Arg::Data(128), END]),
            Call { dll: Dll::User32, function: "wvsprintfA", args: vec![Arg::Data(192), Arg::Data(17), Arg::Data(0)] },
        ],
        b"sake-bench-write\0%u %x|",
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

/// `C:\written.txt` を一度だけ作り、16 バイトの WriteFile を `TIMES` 回繰り返す実行ファイル。開く・閉じるの費用を
/// 含まないので、回数を変えた二つの差は WriteFile 一回の費用になる。
///
/// # 契約
/// - 後: 作るのを一度行い、書くのを TIMES 回繰り返す実行ファイル @test(the_scenarios_of_shard_0_exit)
#[must_use]
pub fn rewrite_loop<const TIMES: u32>() -> Vec<u8> {
    program_prepared(
        1,
        &[
            call("CreateFileA", &[Arg::Name(Name::Written), Arg::Value(0x4000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(2), Arg::Value(0x80), Arg::Value(0)]),
            call("WriteFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(16), Arg::Data(16), Arg::Value(0)]),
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
