//! 測った後に答える頼み。

use sake_save::Save;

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
    /// GetOverhangMetrics。
    Overhang {
        /// レイアウト。
        this: u32,
        /// 出力先。
        out: u32,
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
            Self::Metrics { this, .. } | Self::Metrics1 { this, .. } | Self::Lines { this, .. } | Self::Clusters { this, .. } | Self::MinWidth { this, .. } | Self::Point { this, .. } | Self::Position { this, .. } | Self::Range { this, .. } | Self::Overhang { this, .. } | Self::Draw { this, .. } | Self::SignSize { this, .. } | Self::SignOverhang { this, .. } | Self::SignDraw { this, .. } => this,
        }
    }
}
