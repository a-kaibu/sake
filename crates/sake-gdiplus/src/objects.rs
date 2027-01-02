//! GDI+ がゲストにポインタで渡す物 (行列・道・筆・線の端・ペン・領域・文字の並べ方・絵・描く先・書体の族とその集まり・フォント・`ImageAttributes`) の表と、その受け渡し。
//!
//! 渡した物は種類ごとの表に持ち、ポインタの番号は種類をまたいで一つの数えから作る。だから、種類の違うポインタを渡しても別の物とは
//! 取り違えず、[`GdiplusCase::UnknownObject`] で止まる。消した物の番号は二度と渡さない。

use sake_save::Save;
use sake_ordered::BTreeMap;

use crate::attributes::Attributes;
use crate::brush::Brush;
use crate::cap::Cap;
use sake_gdiplus_rules::effect::Blur;
use crate::font::Font;
use crate::font::family::{Collection, Family};
use sake::run::CodePage;
use sake_gdiplus_core::font::tables::Tables;
use crate::format::{Format, Generic};
use crate::graphics::Graphics;
use crate::image::Image;
use crate::matrix::Matrix;
use crate::path::Path;
use crate::pen::Pen;
use crate::region::Region;



/// 絵の操作が借りる表。
pub(super) struct Painted<'a> {
    pub(super) made: &'a mut u32,
    pub(super) images: &'a mut BTreeMap<u32, Image>,
    pub(super) graphics: &'a BTreeMap<u32, Graphics>,
}

/// 描くのに読む表。
pub(super) struct Drawn<'a> {
    pub(super) brushes: &'a BTreeMap<u32, Brush>,
    pub(super) pens: &'a BTreeMap<u32, Pen>,
    pub(super) attributes: &'a BTreeMap<u32, Attributes>,
    pub(super) paths: &'a BTreeMap<u32, Path>,
    pub(super) fonts: &'a BTreeMap<u32, Font>,
    pub(super) formats: &'a BTreeMap<u32, Format>,
    pub(super) families: &'a mut BTreeMap<u32, Family>,
    pub(super) regions: &'a mut BTreeMap<u32, Region>,
}

/// 渡した物の表。
#[derive(Debug, Default, Save)]
pub(super) struct Objects {
    /// 行列。
    matrices: BTreeMap<u32, Matrix>,
    /// 道。
    paths: BTreeMap<u32, Path>,
    /// 輪郭を道にしたことのある機械の族の名前。
    outlined: Vec<Vec<u16>>,
    /// 筆。
    brushes: BTreeMap<u32, Brush>,
    /// 線の端。
    caps: BTreeMap<u32, Cap>,
    /// 画像の効果 (ぼかしの引数)。
    effects: BTreeMap<u32, Blur>,
    /// 線を引くペン。
    pens: BTreeMap<u32, Pen>,
    /// 領域。
    regions: BTreeMap<u32, Region>,
    /// 文字の並べ方。
    formats: BTreeMap<u32, Format>,
    /// 絵。
    images: BTreeMap<u32, Image>,
    /// 描く先。
    graphics: BTreeMap<u32, Graphics>,
    /// 書体の族。
    families: BTreeMap<u32, Family>,
    /// 族の集まり。
    collections: BTreeMap<u32, Collection>,
    /// フォント。
    fonts: BTreeMap<u32, Font>,
    /// 渡した機械の族のポインタ (一覧の番号ごと)。
    lent: BTreeMap<usize, u32>,
    /// 渡した機械の書体の集まりのポインタ。
    installed: Option<u32>,
    /// 渡した共有の並べ方のポインタ。
    generics: BTreeMap<Generic, u32>,
    /// これまでに渡した物の数。
    made: u32,
    /// これまでに配った、保存と入れ物の番号の数。
    states: u32,
    /// `ImageAttributes`。
    attributes: BTreeMap<u32, Attributes>,
}

impl Objects {
    /// 渡した物を全て消す (GDI+ が終わると、残ったポインタは使えない)。
    pub(super) fn clear(&mut self) {
        *self = Objects { made: self.made, states: self.states, ..Objects::default() };
    }

    /// 行列を渡す先: これまでに渡した物の数と、行列の表。
    pub(super) const fn matrix_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Matrix>) {
        (&mut self.made, &mut self.matrices)
    }

    /// 並べ方を渡す先: これまでに渡した物の数、並べ方の表、渡した共有の並べ方。
    pub(super) const fn format_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Format>, &mut BTreeMap<Generic, u32>) {
        (&mut self.made, &mut self.formats, &mut self.generics)
    }

    /// 線の端を渡す先: これまでに渡した物の数、端の表、道の表。
    pub(super) const fn cap_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Cap>, &BTreeMap<u32, Path>) {
        (&mut self.made, &mut self.caps, &self.paths)
    }

    /// 描く先の関数が使う表: 描く先の表、行列の表、配った保存と入れ物の番号の数。
    pub(super) const fn graphics_shelf(&mut self) -> (&mut BTreeMap<u32, Graphics>, &mut BTreeMap<u32, Matrix>, &mut u32) {
        (&mut self.graphics, &mut self.matrices, &mut self.states)
    }

    /// 効果を渡す先: これまでに渡した物の数と、効果の表。
    pub(super) const fn effect_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Blur>) {
        (&mut self.made, &mut self.effects)
    }

    /// 効果を掛ける関数が使う表: 絵の関数が使う表と、効果の表。
    pub(super) const fn applying_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Image>, &BTreeMap<u32, Graphics>, &BTreeMap<u32, Blur>) {
        (&mut self.made, &mut self.images, &self.graphics, &self.effects)
    }

    /// 道を渡す先: これまでに渡した物の数と、道の表。
    pub(super) const fn bounds_shelf(&self) -> (&BTreeMap<u32, Path>, &BTreeMap<u32, Matrix>) {
        (&self.paths, &self.matrices)
    }

    pub(super) const fn path_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Path>) {
        (&mut self.made, &mut self.paths)
    }

    /// 文章の輪郭を道へ足す関数の借りる表: 道と並べ方と族。
    pub(super) const fn string_shelf(&mut self) -> (&mut BTreeMap<u32, Path>, &BTreeMap<u32, Format>, &mut BTreeMap<u32, Family>, &mut Vec<Vec<u16>>) {
        (&mut self.paths, &self.formats, &mut self.families, &mut self.outlined)
    }

    /// 絵の関数が使う表: これまでに渡した物の数、絵の表。
    pub(super) const fn image_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Image>, &BTreeMap<u32, Graphics>) {
        (&mut self.made, &mut self.images, &self.graphics)
    }

    /// 描く・文章・ビットマップの関数が使う表: 絵の操作が借りる表と、描くのに読む表。
    pub(super) const fn drawing_shelf(&mut self) -> (Painted<'_>, Drawn<'_>) {
        let painted = Painted { made: &mut self.made, images: &mut self.images, graphics: &self.graphics };
        let drawn = Drawn { brushes: &self.brushes, pens: &self.pens, attributes: &self.attributes, paths: &self.paths, fonts: &self.fonts, formats: &self.formats, families: &mut self.families, regions: &mut self.regions };
        (painted, drawn)
    }

    /// 切り抜きの関数が使う表: 描く先の表、道の表、領域の表。
    /// 切り抜きを写す関数が使う表: 描く先と領域の表。
    pub(super) const fn copy_shelf(&mut self) -> (&mut BTreeMap<u32, Graphics>, &mut BTreeMap<u32, Region>) {
        (&mut self.graphics, &mut self.regions)
    }

    pub(super) const fn clip_shelf(&mut self) -> (&mut BTreeMap<u32, Graphics>, &BTreeMap<u32, Path>, &BTreeMap<u32, Region>) {
        (&mut self.graphics, &self.paths, &self.regions)
    }

    /// 筆の関数が使う表: これまでに渡した物の数、筆、行列、道の表。
    pub(super) const fn brush_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Brush>, &mut BTreeMap<u32, Matrix>, &BTreeMap<u32, Path>) {
        (&mut self.made, &mut self.brushes, &mut self.matrices, &self.paths)
    }

    /// 絵の筆が絵を分け合うときの表: これまでに渡した物の数と、筆の表と、絵の表と、絵の属性の表。
    pub(super) const fn sharing_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Brush>, &mut BTreeMap<u32, Image>, &BTreeMap<u32, Attributes>) {
        (&mut self.made, &mut self.brushes, &mut self.images, &self.attributes)
    }

    /// ペンを渡す先: これまでに渡した物の数、ペンの表、筆の表。
    pub(super) const fn pen_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Pen>, &BTreeMap<u32, Brush>, &mut BTreeMap<u32, Cap>) {
        (&mut self.made, &mut self.pens, &self.brushes, &mut self.caps)
    }

    /// 領域の関数が使う表: これまでに渡した物の数、領域の表、描く先の表。
    pub(super) const fn region_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Region>, &BTreeMap<u32, Graphics>) {
        (&mut self.made, &mut self.regions, &self.graphics)
    }

    /// `ImageAttributes` を渡す先: これまでに渡した物の数と、その表。
    pub(super) const fn attributes_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Attributes>) {
        (&mut self.made, &mut self.attributes)
    }

    /// 族と集まりの表。
    pub(super) const fn font_tables(&mut self, code_page: CodePage) -> Tables<'_> {
        Tables { made: &mut self.made, families: &mut self.families, collections: &mut self.collections, lent: &mut self.lent, installed: &mut self.installed, code_page }
    }

    /// フォントの関数が使う表: 族と集まりの表、フォントの表、描く先の表。
    pub(super) const fn typeface_shelf(&mut self, code_page: CodePage) -> (Tables<'_>, &mut BTreeMap<u32, Font>, &BTreeMap<u32, Graphics>) {
        let tables = Tables { made: &mut self.made, families: &mut self.families, collections: &mut self.collections, lent: &mut self.lent, installed: &mut self.installed, code_page };
        (tables, &mut self.fonts, &self.graphics)
    }

    /// 描く先を作る関数が使う表: これまでに渡した物の数、描く先の表、絵の表。
    pub(super) const fn creation_shelf(&mut self) -> (&mut u32, &mut BTreeMap<u32, Graphics>, &BTreeMap<u32, Image>) {
        (&mut self.made, &mut self.graphics, &self.images)
    }
}
