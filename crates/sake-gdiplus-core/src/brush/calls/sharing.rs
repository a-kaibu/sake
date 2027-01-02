//! 絵の筆の画素を分け合う・手放すことのある、筆の写しと削除と、筆の絵を取り出す関数。

use sake_gdiplus_rules::attributes::Attributes;
use sake_gdiplus_rules::brush::{Brush, Image};
use sake_gdiplus_rules::status::Status;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::GpBrush;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::create::{Discarded, discarded, discarding};
use crate::image::leave::{Discard, leave, share};
use crate::image::sheets::Sheets;
use crate::objects::{Shelf, answer, give, give_to, held};

/// 絵と画素を分け合う筆の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// 筆の表。
    pub brushes: &'a mut BTreeMap<u32, Brush>,
    /// 絵の表。
    pub images: &'a mut BTreeMap<u32, Image>,
    /// 絵の属性の表。
    pub attributes: &'a BTreeMap<u32, Attributes>,
    /// 画素の表。
    pub sheets: &'a mut Sheets,
    /// 渡した画素のブロック。
    pub pixels: &'a mut BTreeSet<u32>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `GdipCloneBrush(筆, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は同じ新しい筆 ([`Brush::copied`]) のポインタを書いて Ok。絵の筆は、絵の画素を分け合う @test(sake_gdiplus_core::brush::calls::tests::sharing::a_texture_brush_shares_its_image)
pub fn clone_brush(mut state: State<'_>, (brush, out): (GpBrush, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let brush = match held(state.brushes, brush.0)? {
        Ok(brush) => brush.clone(),
        Err(status) => return Ok(answer(status)),
    };
    if let Brush::Texture(texture) = &brush {
        share(state.sheets, texture.image.sheet).map_err(Halt::Broken)?;
    }
    give_to(Shelf { made: state.made, table: state.brushes }, &mut state.guest, brush.copied(), out)
}

/// `GdipGetTextureImage(筆, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、絵の筆でなければ `AnotherBrush`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter で出力先に触れない。他は筆の絵の写しのポインタを書いて Ok。写しを変えても筆は変わらない @test(sake_gdiplus_core::brush::calls::tests::sharing::a_texture_brush_shares_its_image)
pub fn get_texture_image(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let image = match held(state.brushes, brush.0)? {
        Ok(Brush::Texture(texture)) => texture.image,
        Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => return Err(Halt::Refused(GdiplusCase::AnotherBrush.into())),
        Err(status) => return Ok(answer(status)),
    };
    share(state.sheets, image.sheet).map_err(Halt::Broken)?;
    give(Shelf { made: state.made, table: state.images }, &mut state.guest, image, out)
}

/// `GdipDeleteBrush(筆)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 筆が NULL なら InvalidParameter、他は筆を消して Ok。絵の筆は絵も消し、分け合う絵が残らなければ画素の後始末を頼む @test(sake_gdiplus_core::brush::calls::tests::sharing::a_texture_brush_shares_its_image)
pub struct Delete;

impl Operation for Delete {
    type Args = (GpBrush,);
    type State<'a> = State<'a>;
    type Ask = Discard;
    type Next = Discarded;

    fn start(state: State<'_>, (brush,): Self::Args) -> Result<Step<Discard, Discarded>, Halt> {
        let sheet = match held(state.brushes, brush.0)? {
            Ok(Brush::Texture(texture)) => Some(texture.image.sheet),
            Ok(Brush::Solid { .. } | Brush::Hatch { .. } | Brush::Line(_) | Brush::PathGradient(_)) => None,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        state.brushes.remove(&brush.0);
        let left = match sheet {
            Some(sheet) => leave(state.sheets, state.pixels, sheet).map_err(Halt::Broken)?,
            None => None,
        };
        Ok(discarding(left))
    }

    fn resume(_: State<'_>, _: Discarded, (): ()) -> Result<Step<Discard, Discarded>, Halt> {
        Ok(discarded())
    }
}
