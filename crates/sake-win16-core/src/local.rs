//! 大きさを変えた局所ヒープの塊に、書き足すこと。

use sake_num::{Absent, OrAbsent as _};
use sake_win16::heap::Resized;

/// 自動データの中の、位置の頭と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bytes {
    /// 頭の位置。
    pub at: u16,
    /// バイト数。
    pub len: u16,
}

/// 塊の大きさを変えた後、自動データに順に書くこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    /// 中身を写す: 前の在りかと、新しい頭の位置。
    pub copy: Option<(Bytes, u16)>,
    /// 塊の位置を持つ欄と、そこに書く位置 (捨てた塊は 0)。
    pub entry: Option<(u16, u16)>,
    /// 0 にする、延びた所。
    pub cleared: Option<Bytes>,
}

impl Settled {
    /// 塊を `resized` にした後に書くこと。`clear` (`LMEM_ZEROINIT`) なら延びた所を 0 にする。
    ///
    /// # 契約
    /// - 後: 動いた塊は両方の大きさに収まる中身を写す。動かせる塊のハンドル (4 で割って 2 余る) は位置を持つ欄を指す @test(a_resized_piece_keeps_what_fits)
    #[must_use]
    pub fn of(resized: Resized, clear: bool) -> Settled {
        let Resized { handle, from, to } = resized;
        let copy = match (from.at, to.at) {
            (Some(old), Some(new)) if old != new => Some((Bytes { at: old, len: from.size.min(to.size) }, new)),
            _ => None,
        };
        let entry = (handle % 4 == 2).then(|| (handle, to.at.absent(Absent::Omitted, 0)));
        let cleared = match (to.at, to.size.checked_sub(from.size)) {
            (Some(at), Some(len)) if clear && len > 0 => Some(Bytes { at: at.saturating_add(from.size), len }),
            _ => None,
        };
        Settled { copy, entry, cleared }
    }
}

#[cfg(test)]
mod tests;
