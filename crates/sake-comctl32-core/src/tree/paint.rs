//! 木の絵 (Windows 実機 guest/treepaint.golden)。
//!
//! - 親の WM_CTLCOLOREDIT のブラシで塗ったクライアントに、見える行を上から描く。行は左端から名前の右端までを窓の地の色で塗る。
//!   線があるときの木の最初の根の項目だけは、名前の左側の一番上の 1 行を塗らずに残す。
//! - 線 (TVS_HASLINES) は、座標が偶数の画素の点線。縦の線は項目の段の列を通り、横の線は列から名前の左端まで。
//! - 開くボタン (TVS_HASBUTTONS) は列を中心にした一辺 9 の枠で、横の棒と、畳んでいれば縦の棒。
//! - 行の中の列の中心は上の端から 10。線があるときの木の最初の根の項目だけは 8。
//! - 名前の欄は、落とし先か、焦点を持つ木の選んだ項目が選びの色。焦点の無い木の選んだ項目は TVS_SHOWSELALWAYS なら面の色。
//!   焦点を持つ木の選んだ項目は点線の枠で囲む。

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};

use super::metrics::Client;
use super::{Declared, EXPANDED, ItemId, Tree};

/// ボタンの中の棒が枠より中心に寄る幅。
const BAR_INSET: i32 = 2;
/// 名前の欄の左端から文字まで。
const TEXT_INDENT: i32 = 2;
/// I_IMAGECALLBACK。
const IMAGE_CALLBACK: i32 = -1;
/// TVIS_CUT と TVIS_OVERLAYMASK。
const DECORATED: u32 = 0x0F04;

/// 絵の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// 窓の地。
    Window,
    /// 窓の文字。
    Text,
    /// 線とボタンの枠。
    Line,
    /// 選びの地。
    Highlight,
    /// 選びの文字。
    HighlightText,
    /// 焦点の無い選びの地。
    Face,
}

/// 描くもの一つ (座標は木のクライアント)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// 矩形を塗る。
    Fill(Rect<i32>, Ink),
    /// 画像の一覧の画像を、透ける所を残して左上を `at` に描く。
    Picture {
        /// 画像の一覧のハンドル。
        list: u32,
        /// 画像の番号。
        index: u32,
        /// 左上。
        at: Point<i32>,
    },
    /// 焦点の点線の枠。二つの色は枠の下の地と文字の色。
    Focus {
        /// 枠。
        at: Rect<i32>,
        /// 地の色。
        ground: Ink,
        /// 文字の色。
        letters: Ink,
    },
    /// 項目の名前を `at` を左上にして書く。
    Label {
        /// 項目。
        item: ItemId,
        /// 文字の左上。
        at: Point<i32>,
        /// 色。
        ink: Ink,
    },
}

/// 描き方を決める、木の外のこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// クライアントの大きさ。
    pub client: Client,
    /// TVS_HASLINES。
    pub lines: bool,
    /// TVS_SHOWSELALWAYS。
    pub show_selection: bool,
    /// 鍵盤の焦点を持つか。
    pub focused: bool,
    /// 書体の tmHeight。
    pub tall: i32,
}

/// 測っていない組み合わせ: 落とし先があるときに、焦点の無い TVS_SHOWSELALWAYS の木の選び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// 一辺 1 の矩形。
const fn dot(x: i32, y: i32) -> Rect<i32> {
    Rect { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) }
}

/// `from` 以上 `to` 未満の偶数の画素の点 (縦の線)。
fn column(out: &mut Vec<Draw>, x: i32, from: i32, to: i32) {
    dotted(out, x, from.saturating_add(from & 1), to);
}

/// `from` から一つおきに `to` 未満の点 (縦の線)。
fn dotted(out: &mut Vec<Draw>, x: i32, from: i32, to: i32) {
    let mut y = from;
    while y < to {
        out.push(Draw::Fill(dot(x, y), Ink::Line));
        y = y.saturating_add(2);
    }
}

/// `from` から一つおきに `to` 未満の点 (横の線)。
fn row(out: &mut Vec<Draw>, y: i32, from: i32, to: i32) {
    let mut x = from;
    while x < to {
        out.push(Draw::Fill(dot(x, y), Ink::Line));
        x = x.saturating_add(2);
    }
}

/// 中心 `middle` の、中心からの幅 `half` の開くボタン。
fn button(out: &mut Vec<Draw>, middle: Point<i32>, half: i32, open: bool) {
    let Point { x, y } = middle;
    let reach = |by: i32| Rect { left: x.saturating_sub(by), top: y.saturating_sub(by), right: x.saturating_add(by).saturating_add(1), bottom: y.saturating_add(by).saturating_add(1) };
    out.push(Draw::Fill(reach(half), Ink::Line));
    out.push(Draw::Fill(reach(half.saturating_sub(1)), Ink::Window));
    let bar = reach(half.saturating_sub(BAR_INSET));
    out.push(Draw::Fill(Rect { top: y, bottom: y.saturating_add(1), ..bar }, Ink::Text));
    if !open {
        out.push(Draw::Fill(Rect { left: x, right: x.saturating_add(1), ..bar }, Ink::Text));
    }
}

impl Tree {
    /// 項目の段の列の中心の x。列の無い段 (根の線の無い根) は `None`。
    fn column_of(&self, item: ItemId) -> Option<i32> {
        let indent = self.metrics.indent;
        let picture = self.text_left(item).saturating_sub(self.metrics.image_slot());
        // 画像の一覧があるときの列は一つ左 (guest/treeimage.golden)。
        let shift = i32::from(self.metrics.images.is_some());
        let x = picture.saturating_sub(indent).saturating_add(indent.checked_div(2)?).saturating_sub(shift);
        (picture >= indent).then_some(x)
    }

    /// 同じ親の次の項目があるか。
    fn followed(&self, item: ItemId) -> bool {
        let parent = self.node(item).and_then(super::Node::parent);
        self.siblings(parent).is_some_and(|siblings| siblings.last() != Some(&item))
    }

    /// 上の端が `top` の行の、項目の線とボタン。
    fn branches(&self, out: &mut Vec<Draw>, item: ItemId, top: i32, lines: bool) {
        let Some(node) = self.node(item) else {
            return;
        };
        let bottom = top.saturating_add(self.metrics.height);
        let first = self.roots.first() == Some(&item);
        // 列の中心の高さは行の半ばの偶数の画素で、線のある最初の根の項目は下へ丸め、他は上へ丸める。
        let half = self.metrics.height.checked_div(2).absent(Absent::DividedByZero, 0);
        let centre = top.saturating_add(half);
        let middle = if first && lines { centre & !1 } else { centre.saturating_add(centre & 1) };
        if lines {
            let mut above = node.parent();
            while let Some(ancestor) = above {
                if let Some(x) = self.column_of(ancestor).filter(|_| self.followed(ancestor)) {
                    column(out, x, top, bottom);
                }
                above = self.node(ancestor).and_then(super::Node::parent);
            }
        }
        let Some(x) = self.column_of(item) else {
            return;
        };
        let parental = !node.children().is_empty() || node.content.children == Declared::Yes;
        let size = self.metrics.indent.saturating_sub(1).checked_div(4).absent(Absent::DividedByZero, 0);
        let boxed = self.metrics.buttons && parental;
        if lines {
            // ボタンのある項目の下と右の線は、枠の外の 2 画素目から始まる (guest/treeimage.golden)。
            let clear = size.saturating_add(2);
            if !first {
                column(out, x, top, middle);
            }
            if self.followed(item) {
                // 最初の根の項目の下の点は、ほかの点と同じく偶数の行に揃う (guest/treeimage.golden の large)。
                if boxed && !first {
                    dotted(out, x, middle.saturating_add(clear), bottom);
                } else if boxed {
                    column(out, x, middle.saturating_add(size).saturating_add(1), bottom);
                } else {
                    column(out, x, middle, bottom);
                }
            }
            let start = if boxed { x.saturating_add(clear) } else { x };
            row(out, middle, start, self.text_left(item).saturating_sub(self.metrics.image_slot()));
        }
        if boxed {
            button(out, Point { x, y: middle }, size, node.state() & EXPANDED != 0);
        }
    }

    /// 上の端が `top` の行の画像。番号が範囲の外の項目は何も描かない (番号の数は描く側が確かめる)。
    fn picture(&self, out: &mut Vec<Draw>, item: ItemId, top: i32) -> Result<(), Unmeasured> {
        let (Some(images), Some(node)) = (self.metrics.images, self.node(item)) else {
            return Ok(());
        };
        // I_IMAGECALLBACK と、切り取りや重ね絵の状態の描き方は測っていない。
        let chosen = self.caret == Some(item);
        let number = if chosen { node.content.selected_image } else { node.content.image };
        if number == IMAGE_CALLBACK || node.state() & DECORATED != 0 {
            return Err(Unmeasured);
        }
        let Ok(index) = u32::try_from(number) else {
            return Ok(());
        };
        let spare = self.metrics.height.saturating_sub(images.height).checked_div(2).absent(Absent::DividedByZero, 0);
        let at = Point { x: self.text_left(item).saturating_sub(self.metrics.image_slot()), y: top.saturating_add(spare) };
        out.push(Draw::Picture { list: images.list, index, at });
        Ok(())
    }

    /// 上の端が `top` の行の名前の欄。
    fn label(&self, out: &mut Vec<Draw>, item: ItemId, top: i32, look: Look) -> Result<(), Unmeasured> {
        let left = self.text_left(item);
        let box_ = Rect { left, top, right: left.saturating_add(self.text_width(item)), bottom: top.saturating_add(self.metrics.height) };
        let chosen = self.caret == Some(item);
        let aimed = self.drop == Some(item);
        if chosen && !look.focused && look.show_selection && self.drop.is_some() && !aimed {
            return Err(Unmeasured);
        }
        let (ground, letters) = if aimed || (chosen && look.focused && self.drop.is_none()) {
            (Ink::Highlight, Ink::HighlightText)
        } else if chosen && !look.focused && look.show_selection {
            (Ink::Face, Ink::Text)
        } else {
            (Ink::Window, Ink::Text)
        };
        if ground != Ink::Window {
            out.push(Draw::Fill(box_, ground));
        }
        if chosen && look.focused {
            out.push(Draw::Focus { at: box_, ground, letters });
        }
        let spare = self.metrics.height.saturating_sub(look.tall).max(0);
        let down = spare.checked_div(2).absent(Absent::DividedByZero, 0);
        out.push(Draw::Label { item, at: Point { x: left.saturating_add(TEXT_INDENT), y: top.saturating_add(down) }, ink: letters });
        Ok(())
    }

    /// 木の絵。
    ///
    /// # 契約
    /// - 拒む: 落とし先があるときの、焦点の無い TVS_SHOWSELALWAYS の木の選んだ項目は [`Unmeasured`]
    /// - 後: 見える行ごとに、左端から名前の右端までの地の塗り、線、ボタン、名前 @test(tests::model::painting_covers_the_visible_rows)
    pub fn paint(&self, look: Look) -> Result<Vec<Draw>, Unmeasured> {
        let mut out = Vec::new();
        let mut top = 0_i32;
        for item in self.rows().into_iter().skip(self.top) {
            if top >= look.client.height {
                break;
            }
            let left = self.text_left(item);
            let whole = Rect { left: 0, top, right: left.saturating_add(self.text_width(item)), bottom: top.saturating_add(self.metrics.height) };
            if look.lines && left > 0 && self.roots.first() == Some(&item) {
                // 線がある木の最初の根の項目は、名前の左側の上の端の 1 行を塗らない (guest/treepaint.golden の tinted)。
                out.push(Draw::Fill(Rect { left, ..whole }, Ink::Window));
                out.push(Draw::Fill(Rect { top: top.saturating_add(1), right: left, ..whole }, Ink::Window));
            } else {
                out.push(Draw::Fill(whole, Ink::Window));
            }
            self.branches(&mut out, item, top, look.lines);
            self.picture(&mut out, item, top)?;
            self.label(&mut out, item, top, look)?;
            top = top.saturating_add(self.metrics.height);
        }
        Ok(out)
    }
}

/// 一つの画素の赤・緑・青の二つ組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels {
    /// 片方の色。
    pub one: [u8; 3],
    /// もう片方の色。
    pub other: [u8; 3],
}

/// 焦点の点線の色: 二つの色の成分ごとの排他的論理和。
///
/// # 契約
/// - 後: もう一度片方を重ねると他方に戻る @test(tests::model::mixing_twice_restores_the_colour)
#[must_use]
pub const fn mixed(Channels { one, other }: Channels) -> [u8; 3] {
    let [red, green, blue] = one;
    let [other_red, other_green, other_blue] = other;
    [red ^ other_red, green ^ other_green, blue ^ other_blue]
}
