//! OnLoad で塊の中身を読むときの、読むものと結果。

use sake_save::Save;

use super::super::{Found, Held, APPLICATION};

/// 塊の中の一つの読み。`at` は塊の始まりからの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::incoming::gif) enum Part {
    /// 位置を聞いた。
    #[save(1)]
    Place,
    /// 読む位置へ移った。
    #[save(2)]
    Seek,
    /// 読んだ。
    #[save(3)]
    Read,
    /// 塊の始まりへ戻した。
    #[save(4)]
    Back,
}

/// 位置と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::incoming::gif) struct Extent {
    /// 塊の始まりからの位置。
    #[save(1)]
    pub(super) at: u64,
    /// 長さ。
    #[save(2)]
    pub(super) len: u32,
}

/// OnLoad の作成で終わりまでたどった結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    /// 最初の絵。画面の見出しを持ち、窓は持たない。
    pub first: Found,
    /// 二枚目からの絵。
    pub later: Vec<Found>,
    /// 読み手の窓。
    pub held: Held,
    /// 終わりの印か知らない塊まで調べた。
    pub counted: bool,
}

/// 塊の始まりからの位置にする。
///
/// # 契約
/// - 後: 同じ値 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
pub(super) const fn extent(at: u64, len: u32) -> Extent {
    Extent { at, len }
}

/// コメントかアプリの拡張の、流れから読むもの。
///
/// # 契約
/// - 後: 見出し、小塊、終わりの 0 の順 @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
pub(super) fn extension(label: u8, subs: &[Extent]) -> Vec<Extent> {
    let mut parts = if label == 0xff { vec![extent(0, 3), extent(3, u32::from(APPLICATION))] } else { vec![extent(0, 2)] };
    for &Extent { at, len } in subs {
        if len == 0 {
            parts.push(extent(at, 1));
        } else if label == 0xff {
            parts.push(extent(at, len.saturating_add(1)));
        } else {
            parts.push(extent(at, 1));
            parts.push(extent(at.saturating_add(1), len));
        }
    }
    parts
}
