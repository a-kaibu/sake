//! ウィンドウでない資源 (字形・GC・pixmap・カーソル)。ウィンドウと一つの番号の空間を分け合う。
//!
//! 一つの表に持つので、番号が使われているかの確認と、接続を閉じた時の後始末は、種類を足しても漏れない。

use sake_geom::FillRule;
use sake_geom::{Point, Size};
use sake_ordered::BTreeMap as Map;

use super::id::{ContextId, FontId, PixmapId};
use super::image::{Paint, Picture};
use super::line::{Dashes, Line};
use super::{Client, owner};
use crate::font::Face;
use crate::region::Region;

/// 描く画素と下の画素の合わせ方 (GC の function)。画面の木には、下の文字が残るかだけが要る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Function {
    /// 下を見ずに塗る (GXcopy)。
    Copy,
    /// 下を見ずに塗るが、色は GC の前景と違う (GXclear・GXcopyInverted・GXset)。
    Replace,
    /// 下の模様が残る (GXxor・GXnoop・GXequiv・GXinvert)。文字は読めるまま。
    Keep,
    /// 下の色と混ぜて、文字が読めるかが色に依る。
    Mix,
}

impl Function {
    /// 番号 (0 から 15) から。
    pub(super) const fn of(number: u32) -> Function {
        match number {
            3 => Function::Copy,
            0 | 12 | 15 => Function::Replace,
            5 | 6 | 9 | 10 => Function::Keep,
            _ => Function::Mix,
        }
    }
}

/// 描画の状態 (GC)。
#[derive(Clone, Debug)]
pub(super) struct Context {
    /// 作る時に指定した drawable の深さ。同じ深さの drawable にだけ描ける。
    pub(super) depth: u8,
    pub(super) function: Function,
    /// `ImageText8`・`PolyText8` の字形。
    pub(super) font: Option<FontId>,
    /// 切り抜きの原点。
    pub(super) clip_origin: Point<i32>,
    /// 切り抜く長方形 (原点から)。`None` は切り抜かない。
    pub(super) clip: Option<Region>,
    pub(super) paint: Paint,
    pub(super) line: Line,
    pub(super) dashes: Dashes,
    /// fill-rule が Winding。偽なら EvenOdd。
    pub(super) rule: FillRule,
    /// arc-mode が `PieSlice`。偽なら `Chord`。
    pub(super) pie: bool,
}

impl Context {
    /// GC の属性の番号 `bit` の値を `from` から写す。描画に使わない属性は持たない。
    pub(super) fn take(&mut self, from: &Context, bit: u32) {
        match bit {
            0 => {
                self.function = from.function;
                self.paint.raster = from.paint.raster;
            }
            1 => self.paint.planes = from.paint.planes,
            2 => self.paint.foreground = from.paint.foreground,
            3 => self.paint.background = from.paint.background,
            4 => self.line.width = from.line.width,
            5 => self.line.style = from.line.style,
            6 => self.line.cap = from.line.cap,
            7 => self.line.join = from.line.join,
            20 => self.dashes.offset = from.dashes.offset,
            21 => self.dashes.take_lengths(&from.dashes),
            8 => self.paint.solid = from.paint.solid,
            9 => self.rule = from.rule,
            14 => self.font = from.font,
            16 => self.paint.exposures = from.paint.exposures,
            17 => self.clip_origin.x = from.clip_origin.x,
            18 => self.clip_origin.y = from.clip_origin.y,
            19 => self.clip.clone_from(&from.clip),
            22 => self.pie = from.pie,
            _ => {}
        }
    }
}

/// 画面に出ない画素の置き場。
#[derive(Debug)]
pub(super) struct Pixmap {
    pub(super) depth: u8,
    pub(super) size: Size<u16>,
    pub(super) picture: Picture,
}

#[derive(Debug)]
pub(super) enum Resource {
    Font(Face),
    Context(Context),
    Pixmap(Pixmap),
    /// カーソルは画面の木に出ないので、番号のほかに持つものは無い。
    Cursor,
    /// 色の表。中身は見た目で決まるので、番号のほかに持つものは無い。
    Colormap,
}

#[derive(Debug, Default)]
pub(super) struct Resources(Map<u32, Resource>);

impl Resources {
    pub(super) fn used(&self, id: u32) -> bool {
        self.0.contains_key(&id)
    }

    pub(super) fn insert(&mut self, id: u32, resource: Resource) {
        self.0.insert(id, resource);
    }

    pub(super) fn is_colormap(&self, id: u32) -> bool {
        matches!(self.0.get(&id), Some(Resource::Colormap))
    }

    pub(super) fn font(&self, id: FontId) -> Option<Face> {
        match self.0.get(&id.0) {
            Some(Resource::Font(face)) => Some(*face),
            Some(Resource::Context(_) | Resource::Pixmap(_) | Resource::Cursor | Resource::Colormap) | None => None,
        }
    }

    pub(super) fn context(&self, id: ContextId) -> Option<&Context> {
        match self.0.get(&id.0) {
            Some(Resource::Context(context)) => Some(context),
            Some(Resource::Font(_) | Resource::Pixmap(_) | Resource::Cursor | Resource::Colormap) | None => None,
        }
    }

    pub(super) fn pixmap(&self, id: PixmapId) -> Option<&Pixmap> {
        match self.0.get(&id.0) {
            Some(Resource::Pixmap(pixmap)) => Some(pixmap),
            Some(Resource::Font(_) | Resource::Context(_) | Resource::Cursor | Resource::Colormap) | None => None,
        }
    }

    pub(super) fn pixmap_mut(&mut self, id: PixmapId) -> Option<&mut Pixmap> {
        match self.0.get_mut(&id.0) {
            Some(Resource::Pixmap(pixmap)) => Some(pixmap),
            Some(Resource::Font(_) | Resource::Context(_) | Resource::Cursor | Resource::Colormap) | None => None,
        }
    }

    pub(super) fn colormap(&self, id: u32) -> bool {
        matches!(self.0.get(&id), Some(Resource::Colormap))
    }

    /// `client` の作った色の表の番号。
    pub(super) fn colormaps(&self, client: Client) -> Vec<u32> {
        let mut found = Vec::new();
        for (&id, resource) in &self.0 {
            if owner(id) == Some(client) && matches!(resource, Resource::Colormap) {
                found.push(id);
            }
        }
        found
    }

    pub(super) fn cursor(&self, id: u32) -> bool {
        matches!(self.0.get(&id), Some(Resource::Cursor))
    }

    /// `is` が真になる種類の資源なら捨てて真。
    pub(super) fn free(&mut self, id: u32, is: fn(&Resource) -> bool) -> bool {
        let found = self.0.get(&id).is_some_and(is);
        if found {
            self.0.remove(&id);
        }
        found
    }

    /// `client` の作った資源を捨てる。
    pub(super) fn forget(&mut self, client: Client) {
        self.0.retain(|id, _| owner(*id) != Some(client));
    }
}
