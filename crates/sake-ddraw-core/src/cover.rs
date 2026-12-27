//! 排他の協調レベルと表示モードの切り替えが、画面と協調レベルのウィンドウに順に行うこと (Windows 実機 guest/ddwindow.golden)。

use sake_save::Save;

/// 画面の大きさ (幅・高さ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Extent {
    /// 幅。
    #[save(1)]
    pub width: u32,
    /// 高さ。
    #[save(2)]
    pub height: u32,
}

/// 一つの手。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Move {
    /// 画面の大きさを替える (知らせは送らない)。
    #[save(1)]
    Switch(#[save(1)] Extent),
    /// ウィンドウを左上 (0,0) のこの大きさにする (SetWindowPos、重なりと活性は替えない)。
    #[save(2)]
    Cover(#[save(1)] Extent),
    /// ウィンドウを最前面にする。
    #[save(3)]
    Front,
    /// ウィンドウの最前面をやめる。
    #[save(4)]
    Back,
    /// 親の無いウィンドウに、大きさと深さの WM_DISPLAYCHANGE を送る。
    #[save(5)]
    Announce(#[save(1)] Extent, #[save(2)] u32),
}

/// 切り替え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 排他の協調レベルにする。`screen` は今の画面の大きさ。
    Exclusive {
        /// 今の画面の大きさ。
        screen: Extent,
    },
    /// 排他の協調レベルから通常の協調レベルにする。
    Normal,
    /// 表示モードを決めるか戻す。
    Mode {
        /// 排他の協調レベルか。
        exclusive: bool,
        /// 画面の大きさ。
        screen: Extent,
        /// 深さ。
        bits: u32,
    },
}

/// `change` で順に行う手。
///
/// # 契約
/// - 後: 排他の協調レベルは画面を覆ってから最前面にする。表示モードは画面を替え、排他ならウィンドウを覆い直して最前面にし、最後に知らせる @test(sake_ddraw_core::cover::tests::announces_last)
#[must_use]
pub fn moves(change: Change) -> Vec<Move> {
    match change {
        Change::Exclusive { screen } => vec![Move::Cover(screen), Move::Front],
        Change::Normal => vec![Move::Back],
        Change::Mode { exclusive: true, screen, bits } => vec![Move::Switch(screen), Move::Cover(screen), Move::Front, Move::Announce(screen, bits)],
        Change::Mode { exclusive: false, screen, bits } => vec![Move::Switch(screen), Move::Announce(screen, bits)],
    }
}

#[cfg(test)]
mod tests;
