//! SID のバイトの並びの決まり。

#[cfg(kani)]
mod proofs;
pub mod text;

/// SID の版 (SID_REVISION)。
pub const REVISION: u8 = 1;
/// SID の頭 (版・部分の数・権限) の大きさ。
pub const HEAD: usize = 8;
/// 部分の数の上限 (SID_MAX_SUB_AUTHORITIES)。
pub const MOST_SUB_AUTHORITIES: u8 = 15;

/// 部分の数 `count` の SID の大きさ (バイト)。
///
/// # 契約
/// - 後: 頭の 8 バイトと部分ごとの 4 バイト @kani(sid_shape)
///
/// 篩型で絞らない: 数はどの値でも (掛けて足すだけ)
#[must_use]
pub fn len(count: u8) -> usize {
    HEAD.saturating_add(usize::from(count).saturating_mul(4))
}

/// SID の頭の 2 バイト。
#[derive(Clone, Copy, Debug)]
pub struct Head {
    /// 版。
    pub revision: u8,
    /// 部分の数。
    pub count: u8,
}

/// 頭が `head` の SID が正しいか。
///
/// # 契約
/// - 後: 版の下の 4 ビットが 1 で、部分が 15 個までなら真 (上の 4 ビットは見ない) @kani(sid_shape) @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 版と数はゲストの値で、u8 の全ての値をとる
#[must_use]
pub const fn valid(Head { revision, count }: Head) -> bool {
    revision & 0xF == REVISION && count <= MOST_SUB_AUTHORITIES
}

/// 部分の数 `count` の SID の大きさ (ゲストへ返す値)。
///
/// # 契約
/// - 後: [`len`] と同じ値で 8 以上 @kani(sid_places)
#[flux_rs::spec(fn(u8) -> u32{v: v >= 8})]
#[must_use]
pub fn size(count: u8) -> u32 {
    u32::from(count).saturating_mul(4).saturating_add(8)
}

/// SID の番地。部分の番号と取り違えないための型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At(pub u32);

/// 番地 `sid` の SID の、番号 `index` の部分の番地。
///
/// # 契約
/// - 後: 頭の 8 バイトと番号ごとの 4 バイトだけ先 (部分の数と番号は確かめず、番号 256 も丸めない) @kani(sid_places) @test(sake::guests tokenlevel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (番地は 32 ビットで回す)
#[must_use]
pub const fn sub_authority_at(At(sid): At, index: u32) -> u32 {
    sid.wrapping_add(8).wrapping_add(index.wrapping_mul(4))
}
