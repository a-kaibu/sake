//! プロセスのモジュールの一覧 (K32EnumProcessModules。guest/procmods.golden)。

pub mod calls;
pub mod names;

use sake_winapi::word::Word;

/// 一覧の入れ物に入れる数と、全てに要るバイト数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listing {
    /// 丸ごと収まるハンドルの数。
    pub kept: u32,
    /// 全てのハンドルのバイト数 (呼び手の番地の幅ずつ)。
    pub needed: u32,
}

/// 一覧の入れ物のバイト数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room(pub u32);

/// 番地の幅 `width` の呼び手の、`room` バイトの入れ物に `many` 個のハンドルを書くときの数。
///
/// # 契約
/// - 後: 収まる数は番地の幅ずつ収まる数と `many` の小さい方、要るバイト数は `many` の番地の幅倍 @kani(module_listing)
#[must_use]
#[flux_rs::spec(fn(Room, u32, Word) -> Listing)]
pub const fn listing(room: Room, many: u32, width: Word) -> Listing {
    let (whole, each) = match width {
        Word::Narrow => (room.0 / 4, 4),
        Word::Wide => (room.0 / 8, 8),
    };
    Listing { kept: if whole < many { whole } else { many }, needed: many.saturating_mul(each) }
}

#[cfg(kani)]
mod proofs;
