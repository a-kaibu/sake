//! 測る方法が借りるものと、殻への頼みと、続き。

use sake_font::sysface::FontFile;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::step::Ask;

use super::steps::Call;
use crate::drawing::{Drawing, Painting};
use crate::fallback::{Fallbacks, Tongue};
use crate::fonts::{Collections, Look};
use crate::justify::Page;
use crate::layout;
use crate::layout::measured::Measured;
use crate::mapping;
use crate::sign::Signs;
use crate::typeset::Setting;

/// 組むのに読む表と、測った値を据えるレイアウトの表。
pub trait Table: mapping::Table + layout::calls::Table + Signs {}

impl<T: mapping::Table + layout::calls::Table + Signs> Table for T {}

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
    pub(crate) fn setting(&self) -> Setting<'_> {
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
    /// DetermineMinWidth。
    MinWidth {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// HitTestPoint。
    Point {
        /// レイアウト。
        this: u32,
        /// 点の単精度の語。
        at: [u32; 2],
        /// 後ろ側かと中かの出力先。
        flags: [u32; 2],
        /// 当たりの出力先。
        out: u32,
    },
    /// HitTestTextPosition。
    Position {
        /// レイアウト。
        this: u32,
        /// 位置。
        at: u32,
        /// 後ろ側か。
        trailing: bool,
        /// 点の横と縦の出力先。
        point: [u32; 2],
        /// 当たりの出力先。
        out: u32,
    },
    /// HitTestTextRange。
    Range {
        /// レイアウト。
        this: u32,
        /// 範囲の始めと長さ。
        span: [u32; 2],
        /// 原点の単精度の語。
        origin: [u32; 2],
        /// 出力先。
        out: u32,
        /// 入れ物の数。
        room: u32,
        /// 当たりの数の出力先。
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
    /// 印の IDWriteInlineObject::GetMetrics。
    SignSize {
        /// 印。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// 印の IDWriteInlineObject::GetOverhangMetrics。
    SignOverhang {
        /// 印。
        this: u32,
        /// 出力先。
        out: u32,
    },
    /// 印の IDWriteInlineObject::Draw。
    SignDraw {
        /// 印。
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
    /// 頼まれたレイアウトか印。
    pub(super) const fn this(self) -> u32 {
        match self {
            Self::Metrics { this, .. } | Self::Metrics1 { this, .. } | Self::Lines { this, .. } | Self::Clusters { this, .. } | Self::MinWidth { this, .. } | Self::Point { this, .. } | Self::Position { this, .. } | Self::Range { this, .. } | Self::Draw { this, .. } | Self::SignSize { this, .. } | Self::SignOverhang { this, .. } | Self::SignDraw { this, .. } => this,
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// オブジェクト `object` の方法 `slot` を、`this` の後に引数 `args` を渡して呼ぶ。
    Call {
        /// オブジェクト。
        object: u32,
        /// 仮想関数の番号。
        slot: u32,
        /// 引数。
        args: Vec<Passed>,
    },
    /// 一対一に置けないレイアウトを置く準備 (プロセスで初めてなら最後のエラーを 0 にする)。
    Shaping,
    /// 工場 `factory` の、書体 `look` の実体の新しい参照。
    Face {
        /// 工場。
        factory: u32,
        /// 書体。
        look: Look,
    },
    /// ゲストのメモリの `size` バイトの新しい区画。
    Surface {
        /// 大きさ。
        size: u32,
    },
    /// 描く間に借りた書体の実体と区画を返す。
    Return {
        /// 実体。
        faces: Vec<u32>,
        /// 区画。
        shelf: u32,
    },
}

/// 呼び出しの引数一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Passed {
    /// 値。
    Value(u32),
    /// 中身を置いた区画の番地 (戻った後に読み戻す)。
    Block(Vec<u8>),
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
    /// 作ったポインタか区画の番地。
    Made(u32),
    /// 済んだ。
    Done,
}

impl Ask for Want {
    type Reply = Got;
}

/// 頼みが済んだ後。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Then {
    /// 呼び出しの答えで測りを進める。
    Called(Box<Measuring>),
    /// 切り詰める行を調べる。
    Signing(Box<Measuring>),
    /// 寸法を書く。
    Answering(Asked),
    /// 次の書体の実体を頼む。
    Facing(Box<Painting>),
    /// 区画に中身を書いて描き始める。
    Shelved(Box<Painting>),
    /// 描き手の答えで次を呼ぶ。
    Painting(Box<Drawing>),
    /// 借りたものを返した。
    Returned {
        /// 方法の答え。
        answer: u32,
        /// 放す IDWriteTextRenderer1。
        release: Option<u32>,
    },
    /// IDWriteTextRenderer1 を放した。
    Released(u32),
}
