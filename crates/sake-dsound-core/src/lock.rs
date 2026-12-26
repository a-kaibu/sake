//! IDirectSoundBuffer::Lock の純粋な規則: 出力先の NULL の組、旗、範囲と折り返し。Windows 実機 guest/dslock.golden・dsound.golden。

#[cfg(test)]
mod tests;

/// 四つの出力先 (一つめの番地・長さ、二つめの番地・長さ) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outs {
    /// 範囲を確かめる前に 0 を書く出力先。
    pub zeroed: [bool; 4],
    /// 範囲を確かめに進むか。偽なら E_INVALIDARG。
    pub complete: bool,
}

/// 出力先 (`given` は NULL でないか) の扱い。
///
/// # 契約
/// - 後: 一つめの番地が NULL なら何も書かず、一つめの長さが NULL なら一つめの番地だけに 0 を書く。どちらもあれば NULL でない全てに 0 を書く。進むのは、一つめの二つがあり、二つめが二つともあるか二つとも NULL のとき @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_lock_outs)
///
/// 篩型で絞らない: 真偽はどの組でも
#[must_use]
pub const fn outs(given: [bool; 4]) -> Outs {
    let [first, first_bytes, second, second_bytes] = given;
    let both = first && first_bytes;
    Outs { zeroed: [first, both, both && second, both && second_bytes], complete: both && second == second_bytes }
}

/// 錠の旗の求める範囲の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    /// DSBLOCK_FROMWRITECURSOR: 位置の引数の代わりに書き込み位置から。
    pub from_cursor: bool,
    /// DSBLOCK_ENTIREBUFFER: 長さの引数の代わりにバッファの全体。
    pub entire: bool,
}

/// 旗 `flags` の取り方。
///
/// # 契約
/// - 後: 0 から 3 は下の二つのビットの通り、他のビットがあれば `None` (E_INVALIDARG) @test(sake::guests dsoundrandom::the_default_host_matches_windows) @kani(dsound_lock_flags)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn mode(flags: u32) -> Option<Mode> {
    if flags & !3 != 0 {
        return None;
    }
    Some(Mode { from_cursor: flags & 1 != 0, entire: flags & 2 != 0 })
}

/// 長さ `size` のバッファの `offset` からの `bytes` を、終端で折り返して二つに分けた長さ。
///
/// # 契約
/// - 拒む: 長さ 0、バッファより長い要求、終端以降から始まる要求は `None`
/// - 後: 一つめは終端まで、二つめは先頭からの残り。足すと `bytes` @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_lock_split)
///
/// 篩型で絞らない: 長さと位置はどの値でも (比べて引くだけ)
#[must_use]
pub const fn split(size: u32, offset: u32, bytes: u32) -> Option<(u32, u32)> {
    if bytes == 0 || bytes > size || offset >= size {
        return None;
    }
    let room = size.saturating_sub(offset);
    let first = if bytes < room { bytes } else { room };
    Some((first, bytes.saturating_sub(first)))
}

/// 錠されたままの一続きの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Held {
    /// 先頭の位置 (バイト)。
    #[save(1)]
    pub at: u32,
    /// 長さ (0 でない)。
    #[save(2)]
    pub len: u32,
}

impl Held {
    /// 二つの範囲が同じバイトを持つか。
    #[must_use]
    pub const fn overlaps(self, other: Held) -> bool {
        self.at < other.at.saturating_add(other.len) && other.at < self.at.saturating_add(self.len)
    }
}

/// 範囲 `range` をこのバッファの錠 `own` に足す。`own` か、同じ標本を持つ他のバッファの錠 `others` に重なれば足さずに偽。
///
/// # 契約
/// - 後: 重なれば何も変えず偽、他は `own` の末尾に足して真 (Windows 実機 guest/dsoundrandom.golden の a.・d.) @test(sake::dsound_core lock::tests::held_ranges_never_overlap)
///
/// 篩型で絞らない: 範囲はどの値でも (比べるだけ)
pub fn hold(own: &mut Vec<Held>, others: &[Held], range: Held) -> bool {
    for held in own.iter().chain(others) {
        if held.overlaps(range) {
            return false;
        }
    }
    own.push(range);
    true
}

/// Unlock の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// DS_OK。
    Done,
    /// E_INVALIDARG。何も外さない。
    Refused,
    /// Windows で測っていない組。
    Unmeasured,
}

/// 先頭の位置が `first` と `second` (NULL は `None`) の錠を、この順に外す。長さは見ない。
///
/// # 契約
/// - 拒む: 一つめが NULL で二つめがある組と、一つめが錠の先頭でなく二つめが錠の先頭の組は `Unmeasured`
/// - 後: 両方 NULL は何もせず `Done`。一つめが錠の先頭でなければ何も外さず `Refused`。一つめを外した後、二つめがあって錠の先頭でなければ
///   `Refused` (一つめは外れたまま)、他は `Done` (Windows 実機 guest/dsoundrandom.golden の a.・w.・d.) @test(sake::dsound_core lock::tests::releasing_frees_only_the_named_ranges)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
pub fn release(own: &mut Vec<Held>, first: Option<u32>, second: Option<u32>) -> Release {
    let starts = |own: &[Held], at: u32| own.iter().any(|held| held.at == at);
    let Some(first) = first else {
        return if second.is_none() { Release::Done } else { Release::Unmeasured };
    };
    if !starts(own, first) {
        return if second.is_some_and(|second| starts(own, second)) { Release::Unmeasured } else { Release::Refused };
    }
    own.retain(|held| held.at != first);
    let Some(second) = second else { return Release::Done };
    if !starts(own, second) {
        return Release::Refused;
    }
    own.retain(|held| held.at != second);
    Release::Done
}
