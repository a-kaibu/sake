//! コントロールの絵: 一つの画素の色と文字の左上を、形・大きさ・状態から決める (古典の見た目。Windows 実機 guest/ctlpaint.golden)。
//!
//! - 押しボタンの枠は二重の縁: 外は左と上が COLOR_BTNHIGHLIGHT、右と下が COLOR_3DDKSHADOW、内は左と上が COLOR_3DLIGHT、
//!   右と下が COLOR_BTNSHADOW。角は右と下の色。押している間は左上が 3DDKSHADOW・BTNSHADOW、右下が BTNHIGHLIGHT・3DLIGHT。
//!   既定の押しボタンは外側に 1 画素の COLOR_WINDOWFRAME の枠があり、縁は 1 内側。押している間の縁は 1 画素の COLOR_BTNSHADOW だけ
//!   (guest/dlgspy.golden の ok.down)。
//! - チェックボックスの箱は 13 × 13 で、縦の真ん中の左端。縁は外が左と上 BTNSHADOW、右と下 BTNHIGHLIGHT、内が左と上
//!   3DDKSHADOW、右と下 3DLIGHT、中は COLOR_WINDOW。
//! - 文字は Static が上端、ボタンが縦の (高さ - 文字の高さ - 1) / 2。チェックボックスの文字の左端はフォントの幅で決まる
//!   ([`check_text`])。
//! - フォーカスの枠は、コントロールの左上からの (x + y) が奇数の画素の黒い点線: 押しボタンは縁から 3 内側 (既定なら 4)、チェックボックスは
//!   文字を 1 画素囲む。

use crate::win::cases::User32Case;

/// チェックボックスの箱の一辺。
const BOX: i32 = 13;
/// 押しボタンのフォーカスの枠の、縁からの距離。
const FOCUS_INSET: i32 = 3;
/// チェックの印の一番上の、箱の上からの行。
const MARK_TOP: i32 = 3;
/// チェックの印の行ごとの黒い画素 (下位のビットが箱の左)。
const MARK: [u16; 7] = [0x200, 0x300, 0x388, 0x1D8, 0x0F8, 0x070, 0x020];

/// 絵に使うシステムの色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Color {
    /// COLOR_3DFACE。
    Face,
    /// COLOR_BTNHIGHLIGHT。
    Highlight,
    /// COLOR_3DLIGHT。
    Light,
    /// COLOR_BTNSHADOW。
    Shadow,
    /// COLOR_3DDKSHADOW。
    Dark,
    /// COLOR_WINDOWFRAME。
    Frame,
    /// COLOR_WINDOW。
    Window,
    /// COLOR_WINDOWTEXT。
    Text,
}

impl Color {
    /// GetSysColor の番号。
    ///
    /// # 契約
    /// - 後: その色の COLOR_* の番号 @test(the_push_button_edges)
    ///
    /// 篩型で絞らない: 表の定数を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8)]
    pub(super) const fn index(self) -> u8 {
        match self {
            Self::Window => 5,
            Self::Frame => 6,
            Self::Text => 8,
            Self::Face => 15,
            Self::Shadow => 16,
            Self::Highlight => 20,
            Self::Dark => 21,
            Self::Light => 22,
        }
    }
}

/// 文字の Static の横の揃え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Align {
    /// SS_LEFT。
    Left,
    /// SS_CENTER。
    Center,
    /// SS_RIGHT。
    Right,
}

/// コントロールの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 文字の Static。
    Text(Align),
    /// 押しボタン。
    Push {
        /// 既定の押しボタンか。
        default: bool,
    },
    /// チェックボックス。
    Check {
        /// 印があるか。
        checked: bool,
    },
}

/// 字「0」の幅が `digit` のフォントの、チェックボックスの文字の左端。
///
/// # 契約
/// - 拒む: 測った幅 (6 と 8) の他なら `None`
/// - 後: 幅 6 なら 18、幅 8 なら 19 @test(the_text_places) @kani(user_control_face)
///
/// 篩型で絞らない: 幅はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(i32) -> Option<i32>)]
const fn check_text(digit: i32) -> Option<i32> {
    match digit {
        6 => Some(18),
        8 => Some(19),
        _ => None,
    }
}

/// 絵を決めるもの全て。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    /// 形。
    pub(super) shape: Shape,
    /// 幅。
    pub(super) width: i32,
    /// 高さ。
    pub(super) height: i32,
    /// 文字の幅と高さ (空の文字の幅は 0)。
    pub(super) text: (i32, i32),
    /// フォントの字「0」の幅 (文字が無ければ 0)。
    pub(super) digit: i32,
    /// 押しているか。
    pub(super) pressed: bool,
    /// フォーカスがあるか。
    pub(super) focus: bool,
}

/// 縁の外側と内側の輪の (左と上, 右と下) の色。
type Edge = [(Color, Color); 2];

/// 出っ張った縁。
const RAISED: Edge = [(Color::Highlight, Color::Dark), (Color::Light, Color::Shadow)];
/// 押した縁。
const PUSHED: Edge = [(Color::Dark, Color::Highlight), (Color::Shadow, Color::Light)];
/// 押した既定の押しボタンの縁。
const FLAT: Edge = [(Color::Shadow, Color::Shadow), (Color::Face, Color::Face)];
/// チェックボックスの箱の縁。
const SUNKEN: Edge = [(Color::Shadow, Color::Highlight), (Color::Dark, Color::Light)];

/// 大きさ (`width`, `height`) の箱の縁の (`x`, `y`) の色。角は右と下の色、外側の輪が先。
///
/// # 契約
/// - 拒む: 二重の輪の内側か箱の外なら `None`
/// - 後: 輪の色 @test(the_push_button_edges) @test(the_check_box)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Edge, (i32, i32), (i32, i32)) -> Option<Color>)]
const fn edge(edge: Edge, (width, height): (i32, i32), (x, y): (i32, i32)) -> Option<Color> {
    if x < 0 || y < 0 || x >= width || y >= height {
        return None;
    }
    let (from_right, from_bottom) = (width.saturating_sub(x), height.saturating_sub(y));
    let [(outer_near, outer_far), (inner_near, inner_far)] = edge;
    if from_right == 1 || from_bottom == 1 {
        Some(outer_far)
    } else if x == 0 || y == 0 {
        Some(outer_near)
    } else if from_right == 2 || from_bottom == 2 {
        Some(inner_far)
    } else if x == 1 || y == 1 {
        Some(inner_near)
    } else {
        None
    }
}

impl Look {
    /// 測った見え方か。
    ///
    /// # 契約
    /// - 拒む: 箱か文字かフォーカスの枠の入らない大きさ、文字の無いチェックボックスのフォーカス、[`check_text`] の拒む幅は測っていないのでその場合
    /// - 後: 測った見え方なら `Ok` @test(unmeasured_looks_are_refused) @kani(user_control_face)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), User32Case>)]
    pub(super) const fn measured(&self) -> Result<(), User32Case> {
        let (across, down) = self.text;
        let (room, tall) = match self.shape {
            Shape::Text(_) => (self.width, self.height),
            Shape::Push { .. } => (self.width, self.height.saturating_sub(1)),
            Shape::Check { .. } => {
                if self.height < BOX || (self.focus && across == 0) {
                    return Err(User32Case::UnmeasuredControlFace);
                }
                let focus = if self.focus { 1 } else { 0 };
                let left = match check_text(self.digit) {
                    Some(left) => left,
                    None if across == 0 => 0,
                    None => return Err(User32Case::UnmeasuredControlFace),
                };
                (self.width.saturating_sub(left).saturating_sub(focus), self.height.saturating_sub(1))
            }
        };
        if across > 0 && (across > room || down > tall) { Err(User32Case::ControlTextLargerThanControl) } else { Ok(()) }
    }

    /// 文字の左上。
    ///
    /// # 契約
    /// - 後: 形ごとの置き場所 ([`Look::measured`] の受ける見え方の)。押している押しボタンは右と下へ 1 ずれる @test(the_text_places) @kani(user_control_face)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (飽和で計算する)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> (i32, i32))]
    pub(super) const fn text_at(&self) -> (i32, i32) {
        let (across, down) = self.text;
        let spare = self.width.saturating_sub(across);
        let middle = self.height.saturating_sub(down).saturating_sub(1) / 2;
        match self.shape {
            Shape::Text(Align::Left) => (0, 0),
            Shape::Text(Align::Center) => (spare / 2, 0),
            Shape::Text(Align::Right) => (spare, 0),
            Shape::Push { .. } if self.pressed => ((spare / 2).saturating_add(1), middle.saturating_add(1)),
            Shape::Push { .. } => (spare / 2, middle),
            Shape::Check { .. } => match check_text(self.digit) {
                Some(left) => (left, middle),
                None => (0, middle),
            },
        }
    }

    /// (`x`, `y`) がフォーカスの枠の点か。
    ///
    /// # 契約
    /// - 拒む: フォーカスが無ければ偽
    /// - 後: 枠の線の上で x + y が奇数なら真 @test(the_focus_rectangles)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, i32, i32) -> bool)]
    const fn focus_dot(&self, x: i32, y: i32) -> bool {
        if !self.focus {
            return false;
        }
        let (left, top, right, bottom) = match self.shape {
            Shape::Text(_) => return false,
            Shape::Push { default } => {
                let inset = if default { FOCUS_INSET + 1 } else { FOCUS_INSET };
                (inset, inset, self.width.saturating_sub(inset).saturating_sub(1), self.height.saturating_sub(inset).saturating_sub(1))
            }
            Shape::Check { .. } => {
                let (text_x, text_y) = self.text_at();
                let (across, down) = self.text;
                (text_x.saturating_sub(1), text_y.saturating_sub(1), text_x.saturating_add(across), text_y.saturating_add(down).saturating_add(1))
            }
        };
        let inside = x >= left && x <= right && y >= top && y <= bottom;
        inside && (x == left || x == right || y == top || y == bottom) && x.wrapping_add(y) & 1 == 1
    }

    /// 文字を置く前の (`x`, `y`) の色。
    ///
    /// # 契約
    /// - 後: 枠・箱・印・フォーカスの点の色、他は COLOR_3DFACE @test(the_push_button_edges) @test(the_check_box) @test(the_focus_rectangles)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, i32, i32) -> Color)]
    pub(super) fn pixel(&self, x: i32, y: i32) -> Color {
        if self.focus_dot(x, y) {
            return Color::Text;
        }
        match self.shape {
            Shape::Text(_) => Color::Face,
            Shape::Push { default: false } => {
                let rings = if self.pressed { PUSHED } else { RAISED };
                edge(rings, (self.width, self.height), (x, y)).unwrap_or(Color::Face)
            }
            Shape::Push { default: true } => {
                let on_frame = x == 0 || y == 0 || self.width.saturating_sub(x) == 1 || self.height.saturating_sub(y) == 1;
                if on_frame {
                    return Color::Frame;
                }
                let inner = (self.width.saturating_sub(2), self.height.saturating_sub(2));
                let rings = if self.pressed { FLAT } else { RAISED };
                edge(rings, inner, (x.saturating_sub(1), y.saturating_sub(1))).unwrap_or(Color::Face)
            }
            Shape::Check { checked } => {
                let y = y.saturating_sub(self.height.saturating_sub(BOX) / 2);
                if x < 0 || y < 0 || x >= BOX || y >= BOX {
                    return Color::Face;
                }
                if let Some(color) = edge(SUNKEN, (BOX, BOX), (x, y)) {
                    return color;
                }
                if checked && marked(x, y) {
                    return Color::Text;
                }
                if self.pressed { Color::Face } else { Color::Window }
            }
        }
    }
}

/// 箱の (`x`, `y`) がチェックの印の点か。
///
/// # 契約
/// - 拒む: 印の行の外なら偽
/// - 後: [`MARK`] の行のビットがあれば真 @test(the_check_box)
///
/// 篩型で絞らない: 位置はどの値でも (表の外は偽)
#[must_use]
#[flux_rs::spec(fn(i32, i32) -> bool)]
fn marked(x: i32, y: i32) -> bool {
    let row = usize::try_from(y.saturating_sub(MARK_TOP)).ok().and_then(|row| MARK.get(row)).copied().unwrap_or(0);
    u32::try_from(x).ok().and_then(|x| row.checked_shr(x)).unwrap_or(0) & 1 == 1
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
