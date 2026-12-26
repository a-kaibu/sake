//! GetNextDlgTabItem の決まり (Windows 実機 guest/dlgnext.golden)。
//!
//! ダイアログの子を並びの順にたどり、見えて使える WS_EX_CONTROLPARENT の子は、その子自身の代わりに中の子を並べる。
//! この並びの中の、見えて使える WS_TABSTOP のものを順に巡る。

#[cfg(test)]
mod tests;

/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_DISABLED。
const WS_DISABLED: u32 = 0x0800_0000;
/// WS_TABSTOP。
const WS_TABSTOP: u32 = 0x0001_0000;
/// WS_EX_CONTROLPARENT。
const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;

/// ウィンドウの様式と拡張の様式 ([`crate::template::Styles`]) の、並びの中の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    /// 中の子を並べる。
    Parent,
    /// 並びに置く。`stop` はフォーカスが止まるか。
    Leaf {
        /// 見えて使える WS_TABSTOP か。
        stop: bool,
    },
    /// 見えていて使えない WS_EX_CONTROLPARENT (中を並べるかは測っていない)。
    DisabledParent,
}

/// 子の扱い。
///
/// # 契約
/// - 後: 見える WS_EX_CONTROLPARENT は、使えれば [`Node::Parent`]、使えなければ [`Node::DisabledParent`]。他は [`Node::Leaf`] で、
///   見えて使える WS_TABSTOP だけが止まる @test(a_hidden_parent_is_a_leaf_that_never_stops)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
pub const fn node(styles: crate::template::Styles) -> Node {
    let visible = styles.style & WS_VISIBLE != 0;
    let disabled = styles.style & WS_DISABLED != 0;
    if visible && styles.ex_style & WS_EX_CONTROLPARENT != 0 {
        return if disabled { Node::DisabledParent } else { Node::Parent };
    }
    Node::Leaf { stop: visible && !disabled && styles.style & WS_TABSTOP != 0 }
}

/// 起点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// NULL かダイアログ自身。
    Dialog,
    /// 並びの中の位置。
    Listed(usize),
    /// ダイアログの子孫で、並びに無いもの (中を並べた親や、隠れた親の中の子)。
    Unlisted,
}

/// 進む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 次へ。
    Next,
    /// 前へ。
    Previous,
}

/// 答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// NULL。
    Nothing,
    /// 起点そのもの。
    Start,
    /// 並びの中の位置。
    At(usize),
}

/// 止まるかの並び `stops` の中の、`start` から `way` への答え。`None` は測っていない形 (並びに無い起点で、止まるものが無い)。
///
/// # 契約
/// - 後: ダイアログからの次は初めの止まるもの (無ければ並びの初め、並びが空なら NULL)、前は NULL。並びの中の起点は、その向きに
///   一周して初めの他の止まるもの (無ければ起点)。並びに無い起点は、次なら初め、前なら終わりの止まるもの @test(the_answer_stops_or_falls_back)
///   @test(sake::guests dlgnext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (一周で終わる)
#[must_use]
pub fn walk(stops: &[bool], start: Start, way: Way) -> Option<Found> {
    let first = stops.iter().position(|stop| *stop);
    let last = stops.iter().rposition(|stop| *stop);
    match (start, way) {
        (Start::Dialog, Way::Next) => Some(match first {
            Some(place) => Found::At(place),
            None if stops.is_empty() => Found::Nothing,
            None => Found::At(0),
        }),
        (Start::Dialog, Way::Previous) => Some(Found::Nothing),
        (Start::Unlisted, Way::Next) => first.map(Found::At),
        (Start::Unlisted, Way::Previous) => last.map(Found::At),
        (Start::Listed(at), _) => {
            let (before, from) = stops.split_at_checked(at)?;
            let after = from.get(1..)?;
            let shifted = |place: usize| at.saturating_add(1).saturating_add(place);
            let found = match way {
                Way::Next => after.iter().position(|stop| *stop).map(shifted).or_else(|| before.iter().position(|stop| *stop)),
                Way::Previous => before.iter().rposition(|stop| *stop).or_else(|| after.iter().rposition(|stop| *stop).map(shifted)),
            };
            // 一周して他に止まるものが無ければ起点。
            Some(match found {
                Some(place) => Found::At(place),
                None => Found::Start,
            })
        }
    }
}
