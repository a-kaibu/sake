//! パイプへの問い合わせに返す数: GetNamedPipeInfo の作り、読み方と待ち方、大きさ、覗き見の残り。Windows 実機との照合は sake の
//! guest/pipe.c・guest/npname.c・guest/npmessage.c の縦断試験。

use super::link::{Mode, Side};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// PIPE_NOWAIT。
pub const NOWAIT: u32 = 1;
/// PIPE_READMODE_MESSAGE。
pub const READ_MESSAGE: u32 = 2;
/// 大きさに 0 を渡した名前の無いパイプに置ける量。
pub const DEFAULT_ROOM: u32 = 4096;

/// パイプの作り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// メッセージのパイプか。
    pub message: bool,
    /// 同じ機械の相手だけを受けるか。
    pub local: bool,
}

/// GetNamedPipeInfo の作りのビット。
///
/// # 契約
/// - 後: PIPE_SERVER_END (1)・PIPE_TYPE_MESSAGE (4)・PIPE_REJECT_REMOTE_CLIENTS (8) @kani(named_pipe_modes) @test(kind_bits_name_the_three_properties)
///
/// 篩型で絞らない: ビットの和は Flux の篩型に無い
#[must_use]
pub const fn kind(side: Side, Made { message, local }: Made) -> u32 {
    let server = if matches!(side, Side::Server) { 1 } else { 0 };
    server | if message { 4 } else { 0 } | if local { 8 } else { 0 }
}

/// 読み方と待ち方 `mode` のビット。
///
/// # 契約
/// - 後: PIPE_NOWAIT (1)・PIPE_READMODE_MESSAGE (2) @kani(named_pipe_modes) @test(mode_bits_come_back)
///
/// 篩型で絞らない: ビットの和は Flux の篩型に無い
#[must_use]
pub const fn way(mode: Mode) -> u32 {
    (if mode.nowait { NOWAIT } else { 0 }) | if mode.message { READ_MESSAGE } else { 0 }
}

/// 読み方と待ち方のビット `value` の設定。
///
/// # 契約
/// - 拒む: 知らないビットがあれば `None`
/// - 後: [`way`] で `value` に戻る設定 @kani(named_pipe_modes) @test(mode_bits_come_back)
///
/// 篩型で絞らない: 値はどれでも (ビットを見るだけ)
#[must_use]
pub const fn mode_of(value: u32) -> Option<Mode> {
    if value & !(NOWAIT | READ_MESSAGE) != 0 { None } else { Some(Mode { message: value & READ_MESSAGE != 0, nowait: value & NOWAIT != 0 }) }
}

/// 覗き見が返す「メッセージの残り」。メッセージの区切りの無いパイプでは、0 から見たバイト数を引いた値になる。
///
/// # 契約
/// - 後: `seen` を足すと 0 に戻る値 @kani(pipe_numbers) @test(sizes_match_wide_arithmetic)
///
/// 篩型で絞らない: 32 ビットの剰余の引き算は Flux の篩型に無い
#[must_use]
pub const fn message_left(seen: u32) -> u32 {
    seen.wrapping_neg()
}

/// 大きさ `size` で作ったパイプに置けるバイトの数。
///
/// # 契約
/// - 後: 0 なら [`DEFAULT_ROOM`]、他は `size` @kani(pipe_numbers) @test(sizes_match_wide_arithmetic)
#[flux_rs::spec(fn(size: u32) -> u32[if size == 0 { 4096 } else { size }])]
#[must_use]
pub const fn room(size: u32) -> u32 {
    if size == 0 { DEFAULT_ROOM } else { size }
}
