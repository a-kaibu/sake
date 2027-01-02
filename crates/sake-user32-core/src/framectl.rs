//! DrawFrameControl が塗るもの (Windows 実機 guest/drawframe.golden)。
//!
//! 扱うのは押しボタン (DFC_BUTTON の DFCS_BUTTONPUSH)、チェックボックス ([`check`])、ラジオボタン ([`radio`])、
//! スクロールの矢印 (DFC_SCROLL の上下左右) と大きさを変えるつまみ ([`grip`])、メニューの印 (DFC_MENU、[`menu`])、
//! キャプションのボタン (DFC_CAPTION、[`caption`])。
//! 色は、メニューの印の黒と白のほかはシステムの色の番号。
//!
//! - 面は DrawEdge の EDGE_RAISED で、押し (DFCS_PUSHED・押しボタンの DFCS_CHECKED) は EDGE_SUNKEN。押しボタンは BF_SOFT も立てる。
//!   DFCS_FLAT は BF_FLAT、DFCS_MONO は BF_MONO の縁。中はどの塗り方でも COLOR_3DFACE で塗る。
//! - DFCS_CHECKED の押しボタンの中は、DC の座標の x + y が奇数の画素が COLOR_3DHILIGHT の市松になる。
//! - 矢印の三角はスクロールバーと同じ形 ([`glyph::runs`])。押すと右下へ 1 画素ずれる。DFCS_INACTIVE は押していてもずれず、
//!   COLOR_3DHILIGHT を 1 画素右下に、COLOR_3DSHADOW を元の位置に塗る。DFCS_HOT の矢印は COLOR_HOTLIGHT。押しボタンは
//!   DFCS_INACTIVE と DFCS_HOT で変わらない。
//! - 縁の内側が空なら、塗ったうえで FALSE を返す。DFCS_ADJUSTRECT は内側の矩形を返す。

mod art;
mod caption;
mod captions;
mod check;
mod draw;
mod grip;
mod menu;
mod menus;
mod radio;
mod radios;
mod square;
pub use self::caption::Button;
pub use self::draw::{DrawFrameControl, Picture};
pub use self::grip::grip;
pub use self::menu::Mark;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Rect;

use self::square::{Square, square};

use crate::edge::{BOTTOM, FLAT, LEFT, MIDDLE, MONO, RIGHT, SOFT, TOP, edge};
use crate::scrollctl::glyph::{self, Toward};

/// DFC_CAPTION。
const DFC_CAPTION: u32 = 1;
/// DFC_MENU。
const DFC_MENU: u32 = 2;
/// DFC_SCROLL。
const DFC_SCROLL: u32 = 3;
/// DFC_BUTTON。
const DFC_BUTTON: u32 = 4;
/// DFCS_BUTTONCHECK。
const BUTTON_CHECK: u32 = 0x00;
/// DFCS_BUTTONRADIO。
const BUTTON_RADIO: u32 = 0x04;
/// DFCS_BUTTON3STATE。
const BUTTON_3STATE: u32 = 0x08;
/// DFCS_BUTTONPUSH。
const BUTTON_PUSH: u32 = 0x10;
/// DFCS_INACTIVE。
pub const INACTIVE: u32 = 0x0100;
/// DFCS_PUSHED。
pub const PUSHED: u32 = 0x0200;
/// DFCS_CHECKED。
pub const CHECKED: u32 = 0x0400;
/// DFCS_HOT。
pub const HOT: u32 = 0x1000;
/// DFCS_ADJUSTRECT。
pub const ADJUSTRECT: u32 = 0x2000;
/// DFCS_FLAT。
pub const FLAT_STATE: u32 = 0x4000;
/// DFCS_MONO。
pub const MONO_STATE: u32 = 0x8000;
/// チェックボックスとラジオボタンの、測った一辺の一番大きいもの。
const MOST_MARK_SIDE: i32 = 19;
/// 形の番号の下の 8 ビット。
const SHAPE: u32 = 0x00FF;

/// EDGE_RAISED。
const RAISED: u8 = 5;
/// EDGE_SUNKEN。
const SUNKEN: u8 = 10;

/// COLOR_3DFACE。
pub const FACE: u8 = 15;
/// COLOR_3DSHADOW。
const SHADOW: u8 = 16;
/// COLOR_BTNTEXT。
const TEXT: u8 = 18;
/// COLOR_3DHILIGHT。
pub const HILIGHT: u8 = 20;
/// COLOR_HOTLIGHT。
const HOTLIGHT: u8 = 26;

/// 測ったチェックボックスの状態。
const CHECK_STATES: [u32; 11] = [0, CHECKED, PUSHED, PUSHED | CHECKED, INACTIVE, INACTIVE | CHECKED, HOT, FLAT_STATE, FLAT_STATE | CHECKED, MONO_STATE, MONO_STATE | CHECKED];
/// 測った三状態のチェックボックスの状態。
const THIRD_STATES: [u32; 3] = [0, CHECKED, INACTIVE | CHECKED];

/// 描くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 押しボタン。
    Push,
    /// チェックボックス。`third` は三状態のもの。
    Check {
        /// 三状態。
        third: bool,
    },
    /// スクロールの矢印。
    Arrow(Toward),
    /// ラジオボタン。
    Radio,
    /// メニューの印。
    Menu(Mark),
    /// キャプションのボタン。
    Caption(Button),
    /// 大きさを変えるつまみ。`left` は左下の角へ向くもの。
    Grip {
        /// 左向き。
        left: bool,
    },
}

/// 呼び出しの種類と状態の語。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// `uType`。
    pub kind: u32,
    /// `uState`。
    pub state: u32,
}

/// 扱う呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    /// 描くもの。
    pub kind: Kind,
    /// 形を除いた状態の旗。
    flags: u32,
}

impl Control {
    /// DFCS_ADJUSTRECT があるか。
    #[must_use]
    pub const fn adjusts(self) -> bool {
        self.flags & ADJUSTRECT != 0
    }

    /// 描けたときに LastError を 0 にする (DFC_SCROLL とチェックボックスとラジオボタンとメニューの印とキャプションのボタン)。
    #[must_use]
    pub const fn clears_error(self) -> bool {
        matches!(self.kind, Kind::Arrow(_) | Kind::Grip { .. } | Kind::Check { .. } | Kind::Radio | Kind::Menu(_) | Kind::Caption(_))
    }

    /// 描けなくても LastError を 0 にするか (1x1 の閉じるボタン)。
    #[must_use]
    pub fn clears_anyway(self, rect: [i32; 4]) -> bool {
        let [left, top, right, bottom] = rect;
        self.kind == Kind::Caption(Button::Close) && right.saturating_sub(left) == 1 && bottom.saturating_sub(top) == 1
    }
}

/// `asked` が測ったものなら、その描き方。
#[must_use]
pub fn read(asked: Asked) -> Option<Control> {
    let shape = asked.state & SHAPE;
    let flags = asked.state & !SHAPE;
    let common = INACTIVE | PUSHED | HOT | ADJUSTRECT | FLAT_STATE | MONO_STATE;
    // メニューの印は旗を見ない。測ったのは旗が無いか一つのもの。
    let one = (flags.count_ones() <= 1).then_some(flags);
    let (kind, known) = match (asked.kind, shape) {
        (DFC_CAPTION, 0) => (Kind::Caption(Button::Close), common | CHECKED),
        (DFC_CAPTION, 1) => (Kind::Caption(Button::Minimize), common | CHECKED),
        (DFC_CAPTION, 2) => (Kind::Caption(Button::Maximize), common | CHECKED),
        (DFC_CAPTION, 3) => (Kind::Caption(Button::Restore), common | CHECKED),
        (DFC_CAPTION, 4) => (Kind::Caption(Button::Help), common | CHECKED),
        (DFC_MENU, 0) => (Kind::Menu(Mark::Arrow), one?),
        (DFC_MENU, 1) => (Kind::Menu(Mark::Check), one?),
        (DFC_MENU, 2) => (Kind::Menu(Mark::Bullet), one?),
        (DFC_MENU, 4) => (Kind::Menu(Mark::ArrowRight), one?),
        (DFC_BUTTON, BUTTON_CHECK) if CHECK_STATES.contains(&flags) => (Kind::Check { third: false }, flags),
        (DFC_BUTTON, BUTTON_RADIO) if CHECK_STATES.contains(&flags) => (Kind::Radio, flags),
        (DFC_BUTTON, BUTTON_3STATE) if THIRD_STATES.contains(&flags) => (Kind::Check { third: true }, flags),
        (DFC_BUTTON, BUTTON_PUSH) => (Kind::Push, common | CHECKED),
        (DFC_SCROLL, 0) => (Kind::Arrow(Toward::Up), common),
        (DFC_SCROLL, 1) => (Kind::Arrow(Toward::Down), common),
        (DFC_SCROLL, 2) => (Kind::Arrow(Toward::Left), common),
        (DFC_SCROLL, 3) => (Kind::Arrow(Toward::Right), common),
        (DFC_SCROLL, 0x08) => (Kind::Grip { left: false }, 0),
        (DFC_SCROLL, 0x10) => (Kind::Grip { left: true }, 0),
        _ => return None,
    };
    // FLAT と MONO の両方、熱いと他の見た目の旗の組は測っていない。
    let both = flags & (FLAT_STATE | MONO_STATE) == (FLAT_STATE | MONO_STATE);
    let mixed_hot = flags & HOT != 0 && flags & !(HOT | ADJUSTRECT) != 0;
    (flags & !known == 0 && !both && !mixed_hot).then_some(Control { kind, flags })
}

/// DrawFrameControl 一回がすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 塗る矩形と色の番号。順に塗る。
    pub fills: Vec<([i32; 4], u8)>,
    /// 塗りの後で市松 ([`HILIGHT`] と [`FACE`]) にする矩形。
    pub checker: Option<[i32; 4]>,
    /// 矢印の三角の塗り。市松の後に塗る。
    pub glyphs: Vec<([i32; 4], u8)>,
    /// DFCS_ADJUSTRECT で返す矩形。
    pub rect: [i32; 4],
    /// TRUE を返すか。
    pub done: bool,
    /// ほかを塗る代わりに置くメニューの印。
    pub stamp: Option<Stamp>,
}

/// 白の地に黒で置く印。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// 白で塗る矩形。
    pub ground: [i32; 4],
    /// 白の後に黒で塗る矩形。
    pub ink: Vec<[i32; 4]>,
}

impl Frame {
    /// 矩形 `rect` が空で、何も塗らず FALSE。
    const fn nothing(rect: [i32; 4]) -> Self {
        Self { fills: Vec::new(), checker: None, glyphs: Vec::new(), rect, done: false, stamp: None }
    }
}

/// `rect` (左・上・右・下) に描く `control`。矢印かつまみの短い辺が測った大きさでなければ `None`。
#[must_use]
pub fn frame(control: Control, rect: [i32; 4]) -> Option<Frame> {
    let Control { kind, flags } = control;
    if let Kind::Grip { left } = kind {
        return grip(left, rect);
    }
    if let Kind::Check { third } = kind {
        return mark(Some(third), flags, rect);
    }
    if kind == Kind::Radio {
        return mark(None, flags, rect);
    }
    if let Kind::Menu(shape) = kind {
        return menu::frame(shape, rect);
    }
    let style = if flags & MONO_STATE != 0 {
        MONO
    } else if flags & FLAT_STATE != 0 {
        FLAT
    } else if matches!(kind, Kind::Push | Kind::Caption(_)) {
        SOFT
    } else {
        0
    };
    let checked = flags & CHECKED != 0;
    let shape = if checked || flags & PUSHED != 0 { SUNKEN } else { RAISED };
    let mut face = edge(rect, shape, LEFT | TOP | RIGHT | BOTTOM | MIDDLE | style);
    let [left, top, right, bottom] = face.rect;
    let done = right > left && bottom > top;
    // 縁の後の中の塗りは、MONO でも 3DFACE。
    let mut checker = None;
    if let Some(middle) = face.fills.last_mut() {
        middle.1 = FACE;
        checker = checked.then_some(middle.0);
    }
    let glyphs = match kind {
        Kind::Push | Kind::Grip { .. } | Kind::Check { .. } | Kind::Radio | Kind::Menu(_) => Vec::new(),
        Kind::Arrow(toward) => arrow(toward, flags, rect)?,
        Kind::Caption(button) => inked(&caption::symbol(button, rect)?, flags),
    };
    Some(Frame { fills: face.fills, checker, glyphs, rect: face.rect, done, stamp: None })
}

/// チェックボックス (`third` は三状態か) かラジオボタン (`None`) を、矩形の中の正方形に描く。
fn mark(third: Option<bool>, flags: u32, rect: [i32; 4]) -> Option<Frame> {
    let Square::At { x, y, side } = square(rect, MOST_MARK_SIDE)? else { return Some(Frame::nothing(rect)) };
    let place = Square::At { x, y, side };
    let drawn = match third {
        Some(third) => check::frame(flags, third, place),
        None => radio::frame(flags, place),
    };
    drawn.map(|drawn| Frame { rect, ..drawn })
}

/// 矢印の三角の塗り。
fn arrow(toward: Toward, flags: u32, rect: [i32; 4]) -> Option<Vec<([i32; 4], u8)>> {
    let [left, top, right, bottom] = rect;
    let side = right.saturating_sub(left).min(bottom.saturating_sub(top));
    if side > glyph::MOST_SIDE {
        return None;
    }
    let runs = glyph::runs(toward, Rect { left, top, right, bottom });
    let runs: Vec<[i32; 4]> = runs.iter().map(|run| [run.left, run.top, run.right, run.bottom]).collect();
    Some(inked(&runs, flags))
}

/// 記号の画素の矩形 `runs` を、状態の旗のとおりの色と位置で塗る。
fn inked(runs: &[[i32; 4]], flags: u32) -> Vec<([i32; 4], u8)> {
    let passes: &[(i32, u8)] = if flags & INACTIVE != 0 {
        &[(1, HILIGHT), (0, SHADOW)]
    } else if flags & HOT != 0 {
        &[(0, HOTLIGHT)]
    } else if flags & PUSHED != 0 {
        &[(1, TEXT)]
    } else {
        &[(0, TEXT)]
    };
    let mut fills = Vec::with_capacity(runs.len().saturating_mul(passes.len()));
    for &(by, color) in passes {
        for &[left, top, right, bottom] in runs {
            fills.push(([left.saturating_add(by), top.saturating_add(by), right.saturating_add(by), bottom.saturating_add(by)], color));
        }
    }
    fills
}
