//! 呼び出しの値だけから決まる答え: 面の選び方、位置と長さ。

use super::*;

/// QueryInterface の IID への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// 同じポインタ。
    Same,
    /// 別のオブジェクト。
    Marshaled,
    /// 知らない。
    Unknown,
}

/// `iid` への答え方。
///
/// # 契約
/// - 後: IUnknown・ISequentialStream・IStream は `Same`、IMarshal・IAgileObject は `Marshaled`、他は `Unknown` @kani(mem_stream_faces) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn face(iid: &[u8; 16]) -> Face {
    match *iid {
        IID_IUNKNOWN | IID_ISEQUENTIALSTREAM | IID_ISTREAM => Face::Same,
        IID_IMARSHAL | IID_IAGILEOBJECT => Face::Marshaled,
        _ => Face::Unknown,
    }
}

/// 引数を見ずに決まった答えを返す関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plain {
    /// 溜めた書き込みは無いので、いつも済んでいる。
    Commit,
    /// 取り消しは無い。
    Revert,
    /// 範囲の鍵は無い。
    LockRegion,
    /// 範囲の鍵は無い。
    UnlockRegion,
}

/// 位置 `position`・長さ `length` の流れの、起点 `origin` から `by` 動いた先。
///
/// # 契約
/// - 拒む: 知らない起点は STG_E_INVALIDPARAMETER、0 から 0x7FFFFFFF の外は STG_E_INVALIDFUNCTION
/// - 後: 起点に符号付きの `by` を足した位置 @kani(mem_stream_seek) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn sought(position: u32, length: u32, by: u32, origin: u32) -> Result<u32, u32> {
    let start = match origin {
        SEEK_SET => 0,
        SEEK_CUR => position,
        SEEK_END => length,
        _ => return Err(STG_E_INVALIDPARAMETER),
    };
    match start.checked_add_signed(by.cast_signed()) {
        Some(to) if to <= i32::MAX.cast_unsigned() => Ok(to),
        Some(_) | None => Err(STG_E_INVALIDFUNCTION),
    }
}

/// 位置 `position`・長さ `length` の流れから `count` バイトを頼んで読める数。
///
/// # 契約
/// - 後: 頼んだ数と残りの小さい方 (位置が長さを越えていれば 0) @kani(mem_stream_spans) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn readable(position: u32, length: u32, count: u32) -> u32 {
    let left = length.saturating_sub(position);
    if count < left { count } else { left }
}

/// 位置 `position`・長さ `length` の流れから、64 ビットの数 (`count` と上の `above`) を頼んで写せる数。
///
/// # 契約
/// - 拒む: 位置が長さを越えていて頼んだ数が 0 でなければ `None` (実機は中身の後ろの、別のデータを写す)
/// - 後: 頼んだ数と残りの小さい方 @kani(mem_stream_copies) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn copyable(position: u32, length: u32, count: u32, above: u32) -> Option<u32> {
    let asked = if above == 0 { count } else { u32::MAX };
    if asked != 0 && position > length { None } else { Some(readable(position, length, asked)) }
}

/// 位置 `position` に `count` バイトを書いた後の、位置と長さ (元の長さは `length`)。
///
/// # 契約
/// - 拒む: 書いた終わりが 0x7FFFFFFF を越えれば `None`
/// - 後: 位置は書いた終わり。長さは、数が 0 ならそのまま、他は元の長さと終わりの大きい方 @kani(mem_stream_spans) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn written(position: u32, length: u32, count: u32) -> Option<(u32, u32)> {
    match position.checked_add(count) {
        Some(end) if end <= i32::MAX.cast_unsigned() => Some((end, if count == 0 || end < length { length } else { end })),
        Some(_) | None => None,
    }
}
