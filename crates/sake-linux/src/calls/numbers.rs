//! システムコールの番号の表。番号は CPU ごとに違う。

use crate::abi::Abi;
use crate::calls::Call;

/// `abi` の番号 `number` のシステムコール。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: その番号のシステムコール @test(sort_orders_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
#[must_use]
#[flux_rs::spec(fn(Abi, u32) -> Option<Call>)]
pub const fn numbered(abi: Abi, number: u32) -> Option<Call> {
    match abi {
        Abi::I386 => i386(number),
        Abi::Arm64 => arm64(number),
    }
}

/// i386 の表 (arch/x86/entry/syscalls/syscall_32.tbl)。スレッドの記述子の番号は [`crate::machine::I386`] が持つ。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: i386 の番号 `number` のシステムコール @test(sort_orders_like_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> Option<Call>)]
const fn i386(number: u32) -> Option<Call> {
    Some(match number {
        1 | 252 => Call::Exit,
        3 => Call::Read,
        4 => Call::Write,
        13 => Call::Seconds,
        20 | 224 => Call::Process,
        23 => Call::SetUser16,
        24 | 49 => Call::User16,
        45 => Call::Break,
        46 => Call::SetGroup16,
        47 | 50 => Call::Group16,
        54 => Call::Control,
        64 => Call::Parent,
        76 => Call::OldLimit,
        78 => Call::TimeOfDay,
        91 => Call::Unmap,
        122 => Call::Name,
        125 => Call::Protect,
        145 => Call::ReadVector,
        146 => Call::WriteVector,
        168 => Call::Poll,
        172 => Call::ProcessControl,
        174 => Call::SignalAction,
        175 => Call::SignalMask,
        186 => Call::SignalStack,
        187 => Call::SendFile,
        191 => Call::Limit,
        192 => Call::Map,
        199 | 201 => Call::User,
        200 | 202 => Call::Group,
        213 => Call::SetUser,
        214 => Call::SetGroup,
        239 => Call::SendFile64,
        258 => Call::ThreadAddress,
        265 => Call::Clock,
        311 => Call::RobustList,
        340 => Call::Limits,
        355 => Call::Random,
        386 => Call::Restartable,
        403 => Call::Clock64,
        _ => return None,
    })
}

/// Arm64 の表 (include/uapi/asm-generic/unistd.h)。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: Arm64 の番号 `number` のシステムコール @test(sake-linux::arm64 arm64::programs_end_like_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> Option<Call>)]
const fn arm64(number: u32) -> Option<Call> {
    Some(match number {
        29 => Call::Control,
        63 => Call::Read,
        64 => Call::Write,
        65 => Call::ReadVector,
        66 => Call::WriteVector,
        71 => Call::SendFile64,
        73 => Call::PollFor,
        93 | 94 => Call::Exit,
        96 => Call::ThreadAddress,
        99 => Call::RobustList,
        113 => Call::Clock,
        132 => Call::SignalStack,
        134 => Call::SignalAction,
        135 => Call::SignalMask,
        144 => Call::SetGroup,
        146 => Call::SetUser,
        160 => Call::Name,
        163 => Call::Limit,
        167 => Call::ProcessControl,
        169 => Call::TimeOfDay,
        172 | 178 => Call::Process,
        173 => Call::Parent,
        174 | 175 => Call::User,
        176 | 177 => Call::Group,
        214 => Call::Break,
        215 => Call::Unmap,
        222 => Call::MapBytes,
        226 => Call::Protect,
        261 => Call::Limits,
        278 => Call::Random,
        293 => Call::Restartable,
        _ => return None,
    })
}
