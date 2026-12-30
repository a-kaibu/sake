//! ファイルを書く実行ファイル。

use sake_testkit::synth::{Arg, Name, program_prepared, program_repeated};

use super::{call, times};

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
