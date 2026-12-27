//! プロセスのモジュールの一覧 (K32EnumProcessModules。guest/procmods.golden)。

/// 一覧の入れ物に入れる数と、全てに要るバイト数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listing {
    /// 丸ごと収まるハンドルの数。
    pub kept: u32,
    /// 全てのハンドルのバイト数 (32 ビットの呼び手の 4 バイトずつ)。
    pub needed: u32,
}

/// 一覧の入れ物のバイト数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room(pub u32);

/// `room` バイトの入れ物に `many` 個のハンドルを書くときの数。
///
/// # 契約
/// - 後: 収まる数は 4 バイトずつ収まる数と `many` の小さい方、要るバイト数は `many` の 4 倍 @kani(module_listing)
#[must_use]
#[flux_rs::spec(fn(Room, u32) -> Listing)]
pub const fn listing(room: Room, many: u32) -> Listing {
    let whole = room.0 / 4;
    Listing { kept: if whole < many { whole } else { many }, needed: many.saturating_mul(4) }
}

#[cfg(kani)]
mod proofs;
