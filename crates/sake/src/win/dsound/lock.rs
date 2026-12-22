//! IDirectSoundBuffer::Lock の純粋な規則: 出力先の NULL の組、旗、範囲と折り返し。Windows 実機 guest/dslock.golden・dsound.golden。

/// 四つの出力先 (一つめの番地・長さ、二つめの番地・長さ) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Outs {
    /// 範囲を確かめる前に 0 を書く出力先。
    pub(super) zeroed: [bool; 4],
    /// 範囲を確かめに進むか。偽なら E_INVALIDARG。
    pub(super) complete: bool,
}

/// 出力先 (`given` は NULL でないか) の扱い。
///
/// # 契約
/// - 後: 一つめの番地が NULL なら何も書かず、一つめの長さが NULL なら一つめの番地だけに 0 を書く。どちらもあれば NULL でない全てに 0 を書く。進むのは、一つめの二つがあり、二つめが二つともあるか二つとも NULL のとき @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_lock_outs)
///
/// 篩型で絞らない: 真偽はどの組でも
#[flux_rs::spec(fn([bool; 4]) -> Outs)]
pub(super) const fn outs(given: [bool; 4]) -> Outs {
    let [first, first_bytes, second, second_bytes] = given;
    let both = first && first_bytes;
    Outs { zeroed: [first, both, both && second, both && second_bytes], complete: both && second == second_bytes }
}

/// 錠の旗の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Flags {
    /// 旗なし。渡した範囲を錠する。
    Range,
    /// DSBLOCK_FROMWRITECURSOR: 止まっているバッファでは E_INVALIDARG。
    FromCursor,
    /// E_INVALIDARG。
    Invalid,
    /// Windows で測っていない組か、再生中のバッファでの旗。
    Unmeasured,
}

/// 旗 `flags` の答え。`playing` は再生中か。
///
/// # 契約
/// - 拒む: 再生中のバッファの旗と、二つ以上の旗と知らない旗 (4 の他) は `Unmeasured`
/// - 後: 0 は `Range`、1 は `FromCursor`、2 (DSBLOCK_ENTIREBUFFER) と 4 は `Invalid` @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_lock_flags)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, bool) -> Flags)]
pub(super) const fn flags(flags: u32, playing: bool) -> Flags {
    match (flags, playing) {
        (0, _) => Flags::Range,
        (1, false) => Flags::FromCursor,
        (2 | 4, false) => Flags::Invalid,
        (_, _) => Flags::Unmeasured,
    }
}

/// 長さ `size` のバッファの `offset` からの `bytes` を、終端で折り返して二つに分けた長さ。
///
/// # 契約
/// - 拒む: 長さ 0、バッファより長い要求、終端以降から始まる要求は `None`
/// - 後: 一つめは終端まで、二つめは先頭からの残り。足すと `bytes` @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_lock_split)
///
/// 篩型で絞らない: 長さと位置はどの値でも (比べて引くだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<(u32, u32)>)]
pub(super) const fn split(size: u32, offset: u32, bytes: u32) -> Option<(u32, u32)> {
    if bytes == 0 || bytes > size || offset >= size {
        return None;
    }
    let room = size.saturating_sub(offset);
    let first = if bytes < room { bytes } else { room };
    Some((first, bytes.saturating_sub(first)))
}
