//! 測る方法が借りるものと、殻への頼みと、続き。

use sake_font::sysface::FontFile;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::step::Ask;

use super::steps::Call;
use crate::fallback::{Fallbacks, Tongue};
use crate::fonts::Collections;
use crate::justify::Page;
use crate::layout;
use crate::layout::measured::Measured;
use crate::mapping;
use crate::typeset::Setting;

/// 組むのに読む表と、測った値を据えるレイアウトの表。
pub trait Table: mapping::Table + layout::calls::Table {}

impl<T: mapping::Table + layout::calls::Table> Table for T {}

/// 方法が借りるもの。
pub struct Measurer<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 機械の代わりの書体の表。
    pub fallbacks: &'static Fallbacks,
    /// 利用者の地域の言語。
    pub user: Tongue,
    /// 機械の書体の集まり。
    pub machine: &'static Collections,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 両端揃えの広げ方を決める機械の地域。
    pub page: Page,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

impl Measurer<'_> {
    /// 組むのに読むもの。
    pub(super) fn setting(&self) -> Setting<'_> {
        Setting { table: &*self.table, fallbacks: self.fallbacks, user: self.user, machine: self.machine, files: self.files, page: self.page }
    }

    /// 同じものを借り直す。
    pub(super) fn again(&mut self) -> Measurer<'_> {
        Measurer { table: &mut *self.table, fallbacks: self.fallbacks, user: self.user, machine: self.machine, files: self.files, page: self.page, guest: self.guest.reborrow() }
    }
}

/// 測った後に答える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// IDWriteTextLayout::GetMetrics。
    Metrics {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// IDWriteTextLayout2::GetMetrics。
    Metrics1 {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// GetLineMetrics。`more` は IDWriteTextLayout3 の版。
    Lines {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
        /// 入れ物の数。
        room: u32,
        /// 行の数の出力先。
        total: u32,
        /// IDWriteTextLayout3 の版か。
        more: bool,
    },
    /// GetClusterMetrics。
    Clusters {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
        /// 入れ物の数。
        room: u32,
        /// まとまりの数の出力先。
        total: u32,
    },
    /// Draw。
    Draw {
        /// レイアウト。
        this: u32,
        /// 描き手へ渡す値。
        context: u32,
        /// 描き手。
        renderer: u32,
        /// 原点の単精度の語。
        origin: [u32; 2],
    },
}

impl Asked {
    /// 頼まれたレイアウト。
    pub(super) const fn this(self) -> u32 {
        match self {
            Self::Metrics { this, .. } | Self::Metrics1 { this, .. } | Self::Lines { this, .. } | Self::Clusters { this, .. } | Self::Draw { this, .. } => this,
        }
    }
}

/// 測りの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Phase {
    /// 寸法と条件を読む。
    Reading,
    /// 切り詰めた行の印を読み直す。
    Trimming,
    /// 前の参照を放す。
    Releasing,
}

/// 測っている途中のレイアウト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Measuring {
    /// 測った後に答える頼み。
    pub(super) asked: Asked,
    /// 残りの呼び出し (終わりから)。
    pub(super) rest: Vec<Call>,
    /// 答えを待っている呼び出し。
    pub(super) waiting: Call,
    /// 測った値。
    pub(super) measured: Measured,
    /// 測った値と共に持つ参照。
    pub(super) held: Vec<u32>,
    /// 段。
    pub(super) phase: Phase,
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// オブジェクト `object` の方法 `slot` を、大きさ `blocks` の出力先を渡して呼ぶ。
    Call {
        /// オブジェクト。
        object: u32,
        /// 仮想関数の番号。
        slot: u32,
        /// 出力先の大きさ。
        blocks: &'static [usize],
    },
    /// 一対一に置けないレイアウトを置く準備 (プロセスで初めてなら最後のエラーを 0 にする)。
    Shaping,
    /// 測り終えたレイアウトを描く。
    Draw {
        /// レイアウト。
        this: u32,
        /// 描き手へ渡す値。
        context: u32,
        /// 描き手。
        renderer: u32,
        /// 原点の単精度の語。
        origin: [u32; 2],
    },
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// オブジェクトの方法の結果と、渡した中身を読み戻したもの。
    Returned {
        /// 結果。
        result: u32,
        /// 中身。
        contents: Vec<Vec<u8>>,
    },
    /// 済んだ。
    Done,
}

impl Ask for Want {
    type Reply = Got;
}

/// 頼みが済んだ後。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 呼び出しの答えで測りを進める。
    Called(Box<Measuring>),
    /// 切り詰める行を調べる。
    Signing(Box<Measuring>),
    /// 寸法を書く。
    Answering(Asked),
    /// S_OK を返す。
    Done,
}
