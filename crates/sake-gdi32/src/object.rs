//! オブジェクトを問う関数: GetStockObject・GetObjectType・GetObjectA・GetObjectW。
//!
//! 全て Windows 実機 (guest/stock.golden・guest/gdi.golden・guest/palette.golden) で測った。標準のオブジェクトの
//! 中身は build.rs が guest/stock.golden から作る (`stock_objects`)。GetObjectA の大きさの規則は種類ごとに違う:
//! ブラシは大きさの分まで (12 バイトまで) 書いて常に 12、ペンは 16 より小さければ何も書かずに 0、既定の
//! ビットマップは 24 より小さければ何も書かずに 0、フォントは 28 から 124 までの大きさをそのまま返す、既定の色空間は
//! 0 と ERROR_INSUFFICIENT_BUFFER。

use sake_num::{Absent, OrAbsent};
use sake::win::args::{DataLength, Hdc, Index, ValueType};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use super::{Bitmap, Brush, Format, Hgdi, Life, Object, Surface, device, palette, pen, text::font};
use crate::colorspace::{self, ColorSpace};
use super::family::Family;
use super::surface::Depth;
use sake::win::pixels::Masks;
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::Gdi;

/// オブジェクトを問う関数。
pub static APIS: [Api; 5] = [
    api!(Gdi32, "GetStockObject", portable get_stock_object),
    api!(Gdi32, "GetObjectType", get_object_type),
    api!(Gdi32, "GetObjectA", get_object_a),
    api!(Gdi32, "GetObjectW", get_object_w),
    api!(Gdi32, "GetCurrentObject", get_current_object),
];

/// BITMAP の大きさ。
const BITMAP_LEN: u32 = 24;
/// DIBSECTION の大きさ (BITMAP、BITMAPINFOHEADER、dsBitfields、dshSection、dsOffset)。
const DIBSECTION_LEN: u32 = 84;
/// BI_RGB・BI_BITFIELDS。
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
/// LOGBRUSH の大きさ。
const LOGBRUSH_LEN: u32 = 12;
/// ブラシの GetObjectA で測った最も小さい大きさ。
const MEASURED_BRUSH: u32 = 8;
/// 既定の色空間の GetObjectA で測った大きさ (NULL の 0 と 124)。
const MEASURED_COLORSPACE: [u32; 2] = [0, 124];
/// GetObjectType の種類。
const OBJ_PEN: u32 = 1;
const OBJ_BRUSH: u32 = 2;
const OBJ_PAL: u32 = 5;
/// OBJ_DC (CreateDCA の表示の装置の DC、guest/createdc.golden)。
const OBJ_DC: u32 = 3;
const OBJ_FONT: u32 = 6;
const OBJ_BITMAP: u32 = 7;
const OBJ_REGION: u32 = 8;
const OBJ_MEMDC: u32 = 10;
const OBJ_COLORSPACE: u32 = 14;
const OBJ_METADC: u32 = 4;
const OBJ_METAFILE: u32 = 9;
const OBJ_ENHMETADC: u32 = 12;
const OBJ_ENHMETAFILE: u32 = 13;

/// # 契約
/// - 拒む: 測っていない番号なら `End`
/// - 後: 標準のオブジェクトのハンドル。NULL を返すと測った番号 (-1・9・0x7FFFFFFF) は 0。最後のエラーは変えない @test(the_stock_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Index,)) -> Result<Reply, End>)]
fn get_stock_object(ctx: &mut Ctx<'_, '_, Gdi>, (index,): (Index,)) -> Result<Reply, End> {
    if ctx.dll().absent_stock(index.0) {
        return Ok(Reply::Return(0));
    }
    let handle = ctx.dll().stock(index.0).ok_or(unsupported("GetStockObject", Gdi32Case::UnmeasuredIndex))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: NULL 以外の GDI のオブジェクトでない値、画面とウィンドウの DC なら `End`
/// - 後: CreateDCA の表示の装置の DC (消した後も) 3、ペン 1 (消したものも)、ブラシ 2、パレット 5、フォント 6、ビットマップ 7、メモリ DC 10、色空間 14。NULL は 0 と ERROR_INVALID_HANDLE。最後のエラーは他では変えない @test(the_stock_scenario_translated_matches_windows) @test(sake::guests createdc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi,)) -> Result<Reply, End>)]
fn get_object_type(ctx: &mut Ctx<'_, '_, Gdi>, (object,): (Hgdi,)) -> Result<Reply, End> {
    const API: &str = "GetObjectType";
    if ctx.dll().display(Hgdi(object.0)).is_some() {
        return Ok(Reply::Return(OBJ_DC));
    }
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、種類を値にしてから分ける。
    let kind = ctx.dll().get(Hgdi(object.0)).map(kind_of);
    if object.0 == 0 && kind.is_none() {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    // 消えたペンは、ハンドルの表の同じ場所を次のオブジェクトが使うまで種類が残る (guest/stock.golden の type.deleted)。
    if ctx.dll().gone(object) == Some(Family::Other) {
        return Ok(Reply::Return(OBJ_PEN));
    }
    // 消したメタファイルのハンドルは ERROR_INVALID_HANDLE で 0 (guest/gdimeta.golden の deadtype)。捨てた拡張メタファイルの DC も同じ
    // (guest/gdimetafile.golden の memory.type.after)。
    if ctx.dll().gone(object) == Some(Family::Metafile) || ctx.dll().abandoned_dcs.contains(&object) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    match kind {
        None => Err(unsupported(API, Gdi32Case::NotGdiObjectNotNull)),
        Some(None) => Err(unsupported(API, Gdi32Case::ScreenAndWindowDc)),
        Some(Some(kind)) => Ok(Reply::Return(kind)),
    }
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、ビットマップの無い DC のビットマップなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で 0。DeleteDC で消した DC は 0 @test(sake::guests gdirandom::the_default_host_matches_windows)。他は選んでいるオブジェクトのハンドル: ペン 1、ブラシ 2、パレット 5 (メモリ DC は既定のパレットを返す)、フォント 6、ビットマップ 7 (メモリ DC は既定の 1x1 もハンドルを返す)。領域 8 や他の種類は 0。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, ValueType)) -> Result<Reply, End>)]
fn get_current_object(ctx: &mut Ctx<'_, '_, Gdi>, (dc, kind): (Hdc, ValueType)) -> Result<Reply, End> {
    const API: &str = "GetCurrentObject";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if ctx.dll().is_dead_dc(Hgdi(dc.0)) {
        return Ok(Reply::Return(0));
    }
    let state = super::api::dc_ref_of(ctx.dll(), API, dc.0)?;
    let handle = match kind.0 {
        OBJ_PEN => state.pen.handle().0,
        OBJ_BRUSH => state.brush.0,
        OBJ_PAL => state.palette.0,
        OBJ_FONT => state.font.handle().0,
        OBJ_COLORSPACE => state.attributes.color_space.0,
        OBJ_BITMAP => match state.bitmap() {
            Some(bitmap) => bitmap.0,
            None => return Err(unsupported(API, Gdi32Case::DcWithoutBitmap)),
        },
        _ => 0,
    };
    Ok(Reply::Return(handle))
}

/// GetObjectType の種類。画面とウィンドウの DC (測っていない) は `None`。
///
/// # 契約
/// - 拒む: 画面とウィンドウの DC なら `None`
/// - 後: オブジェクトの GetObjectType の種類 @test(the_stock_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn kind_of(object: &Object) -> Option<u32> {
    match object {
        Object::Pen(..) => Some(OBJ_PEN),
        Object::Brush(_) => Some(OBJ_BRUSH),
        Object::Palette(..) => Some(OBJ_PAL),
        Object::Font(..) => Some(OBJ_FONT),
        Object::Bitmap(..) => Some(OBJ_BITMAP),
        Object::ColorSpace(..) => Some(OBJ_COLORSPACE),
        Object::Region(_) => Some(OBJ_REGION),
        Object::MetaDc(recording) => Some(match recording.format() {
            crate::metafile::Format::Windows => OBJ_METADC,
            crate::metafile::Format::Enhanced => OBJ_ENHMETADC,
        }),
        Object::Metafile(held) => Some(match held.format {
            crate::metafile::Format::Windows => OBJ_METAFILE,
            crate::metafile::Format::Enhanced => OBJ_ENHMETAFILE,
        }),
        Object::Dc(dc) => match dc.state.surface {
            Surface::Bitmap(_) => Some(OBJ_MEMDC),
            Surface::Screen | Surface::Window(_) | Surface::Frame(_) => None,
        },
    }
}

/// GetObject の A と W。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// GetObjectA。
    Ansi,
    /// GetObjectW。
    Wide,
}

impl Form {
    /// API の名前。
    ///
    /// # 契約
    /// - 後: `GetObjectA` か `GetObjectW` @test(sake::guests objectw::the_default_host_matches_windows)
    pub(crate) const fn api(self) -> &'static str {
        match self {
            Form::Ansi => "GetObjectA",
            Form::Wide => "GetObjectW",
        }
    }

    /// LOGFONTA か LOGFONTW の大きさ。
    ///
    /// # 契約
    /// - 後: 60 か 92 @test(sake::guests objectw::the_default_host_matches_windows)
    pub(crate) const fn logfont_len(self) -> u32 {
        match self {
            Form::Ansi => crate::text::logfont::NARROW_LEN,
            Form::Wide => crate::text::logfont::WIDE_LEN,
        }
    }

    /// 色空間の構造体の大きさ (LOGCOLORSPACEA か LOGCOLORSPACEW)。
    const fn color_space_len(self) -> u32 {
        match self {
            Form::Ansi => colorspace::LENGTH_A,
            Form::Wide => colorspace::LENGTH_W,
        }
    }
}

/// 消したオブジェクトの GetObject (guest/gdigone.golden)。
///
/// # 契約
/// - 拒む: DeleteDC していない消した DC か、出力先が NULL で大きさが 0 でなければ `End`
/// - 後: 何も書かず、ビットマップとパレットは最後のエラーを変えずに 0、ブラシとペンは ERROR_INVALID_PARAMETER で 0。出力先が NULL で大きさ 0 なら種類の大きさ (ビットマップ 24、ブラシ 12、ペン 16、パレット 2。ExtCreatePen のペンは ERROR_INVALID_PARAMETER で 0)。領域と DC はどちらも ERROR_INVALID_HANDLE で 0。GDI のオブジェクトでない値は最後のエラーを変えずに 0 @test(sake::guests gdigone::the_default_host_matches_windows) @test(sake::guests objectw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番号と大きさはどの値でも (分けるだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Form, Hgdi, u32, u32) -> Result<Reply, End>)]
fn gone_object(ctx: &mut Ctx<'_, '_, Gdi>, form: Form, object: Hgdi, size: u32, out: u32) -> Result<Reply, End> {
    let api = form.api();
    let Some(gone) = ctx.dll().gone(object) else {
        return Ok(Reply::Return(0));
    };
    if out == 0 && size != 0 {
        return Err(unsupported(api, Gdi32Case::NullOutNonzeroSize));
    }
    let (length, error) = match gone {
        Family::Bitmap => (BITMAP_LEN, None),
        Family::Palette => (palette::OBJECT_LEN, None),
        Family::Brush => (LOGBRUSH_LEN, Some(WinError::INVALID_PARAMETER)),
        Family::Region => return ctx.fail(WinError::INVALID_HANDLE, 0),
        Family::Dc if ctx.dll().is_dead_dc(object) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        Family::Other => (pen::LOGPEN_LEN, Some(WinError::INVALID_PARAMETER)),
        Family::ExtPen => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Family::Dc | Family::Metafile => return Err(unsupported(api, Gdi32Case::NotDcOrGdiObject)),
    };
    match error {
        _ if out == 0 => Ok(Reply::Return(length)),
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(0)),
    }
}

/// # 契約
/// - 拒む: `get_object` の拒むもの
/// - 後: `get_object` の A @test(sake::guests objectw::the_default_host_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_object` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi, DataLength, Va)) -> Result<Reply, End>)]
fn get_object_a(ctx: &mut Ctx<'_, '_, Gdi>, (object, size, out): (Hgdi, DataLength, Va)) -> Result<Reply, End> {
    get_object(ctx, Form::Ansi, Hgdi(object.0), size.0, out.get())
}

/// # 契約
/// - 拒む: `get_object` の拒むもの
/// - 後: `get_object` の W @test(sake::guests objectw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_object` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi, DataLength, Va)) -> Result<Reply, End>)]
fn get_object_w(ctx: &mut Ctx<'_, '_, Gdi>, (object, size, out): (Hgdi, DataLength, Va)) -> Result<Reply, End> {
    get_object(ctx, Form::Wide, Hgdi(object.0), size.0, out.get())
}

/// GetObjectA・GetObjectW: オブジェクトの種類の構造体を書く。
///
/// # 契約
/// - 拒む: GDI が作ったことのある値でオブジェクトでないもの ([`gone_object`] の答える消したものを除く)、種類ごとの測っていない大きさ (ブラシは 1 から 7、4・8 ビットの DIB の 84 以上、パレットは 124 より大きい、色空間は 0・124・A か W の大きさでない)、書けない出力先なら `End`
/// - 後: ブラシは LOGBRUSH を大きさの分まで書いて 12 (NULL も 12)。ペンは `pen_object`、フォントは `font_object`、パレットは `palette_object`、色空間は `color_space_object`。ビットマップは 24 より小さければ 0、他は BITMAP を書いて 24 (NULL も 24)。4・8 ビットでない DIB は 84 以上なら DIBSECTION を書いて 84。領域と DC は ERROR_INVALID_HANDLE で 0。どの DC にも選んでいない消したフォントは、何も書かず、出力先が NULL なら LOGFONT の大きさ、他は 0 (guest/dialog.golden の font.after と guest/objectw.golden の font.gone) @test(sake::guests gdirandom::the_default_host_matches_windows) @test(sake::guests objectw::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Form, Hgdi, u32, u32) -> Result<Reply, End>)]
fn get_object(ctx: &mut Ctx<'_, '_, Gdi>, form: Form, object: Hgdi, size: u32, out: u32) -> Result<Reply, End> {
    let api = form.api();
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、写した値にしてから分ける。
    let words = match ctx.dll().get(object).map(shape_of).absent(Absent::NotFound, Shape::NotObject) {
        Shape::NotObject => return gone_object(ctx, form, object, size, out),
        Shape::Metafile => return Err(unsupported(form.api(), Gdi32Case::NotDcOrGdiObject)),
        // 選んだまま消したフォントは、まだ読める (guest/gdirandom.golden)。
        Shape::DeletedFont(font) if ctx.dll().in_use(object) => return font::font_object(ctx, form, &font, size, out),
        // どの DC にも選んでいない消したフォント (Windows 実機 guest/dialog.golden の font.after: ダイアログが消した書体)。
        Shape::DeletedFont(_) => return Ok(Reply::Return(if out == 0 { form.logfont_len() } else { 0 })),
        Shape::Dc | Shape::Region => return ctx.fail(WinError::INVALID_HANDLE, 0),
        Shape::Pen(pen) => return pen::pen_object(ctx, api, pen, size, out),
        Shape::Font(font) => return font::font_object(ctx, form, &font, size, out),
        Shape::Palette(entries) => return palette::palette_object(ctx, api, &entries, size, out),
        Shape::Brush(brush) => return brush_object(ctx, api, brush, size, out),
        Shape::ColorSpace(space) => return color_space_object(ctx, form, &space, size, out),
        Shape::DefaultBitmap => return bitmap_object(ctx, api, &super::DEFAULT_BITMAP_OBJECT, None, size, out),
        Shape::Device(words) => return bitmap_object(ctx, api, &words, None, size, out),
        Shape::Bitmap(words, rest) => (words, rest),
    };
    let (words, rest) = words;
    match rest {
        Some(rest) => bitmap_object(ctx, api, &words, Some(rest), size, out),
        // 4・8 ビットの DIB は DIBSECTION の残り (色の数) を測っていない。
        None if size >= DIBSECTION_LEN && out != 0 => Err(unsupported(api, Gdi32Case::DibOtherObjectSize)),
        None => bitmap_object(ctx, api, &words, None, size, out),
    }
}

/// ビットマップの GetObject: BITMAP の 6 語 `words` と、DIB なら DIBSECTION の残り `rest`。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら大きさによらず 24。大きさが 24 より小さければ何も書かずに 0。`rest` があり大きさが 84 以上なら DIBSECTION を書いて 84、他は BITMAP の 24 バイトを書いて 24 (最後のエラーは変えない) @test(sake::guests objectw::the_default_host_matches_windows) @test(sake::guests devbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &[u32; 6], Option<[u32; 15]>, u32, u32) -> Result<Reply, End>)]
fn bitmap_object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, words: &[u32; 6], rest: Option<[u32; 15]>, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(BITMAP_LEN));
    }
    if size < BITMAP_LEN {
        return Ok(Reply::Return(0));
    }
    match rest {
        Some(rest) if size >= DIBSECTION_LEN => {
            let mut all = words.to_vec();
            all.extend_from_slice(&rest);
            write_words(ctx, api, &all, out)?;
            Ok(Reply::Return(DIBSECTION_LEN))
        }
        Some(_) | None => {
            write_words(ctx, api, words, out)?;
            Ok(Reply::Return(BITMAP_LEN))
        }
    }
}

/// 色空間の GetObject。
///
/// Windows (guest/objectw.golden): 出力先が NULL か大きさが構造体に足りなければ ERROR_INSUFFICIENT_BUFFER で 0。足りれば
/// LOGCOLORSPACE を書いて sRGB のプロファイルの名前を求める。返す値は W は大きさ、A は 0 (A の構造体を書いても 0)。
///
/// # 契約
/// - 拒む: 0・124・A か W の大きさでないか、書けない出力先なら `End`
/// - 後: 上の答え @test(sake::guests objectw::the_default_host_matches_windows) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Form, &ColorSpace, u32, u32) -> Result<Reply, End>)]
fn color_space_object(ctx: &mut Ctx<'_, '_, Gdi>, form: Form, space: &ColorSpace, size: u32, out: u32) -> Result<Reply, End> {
    let api = form.api();
    if out == 0 {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    if !MEASURED_COLORSPACE.contains(&size) && size != colorspace::LENGTH_A && size != colorspace::LENGTH_W {
        return Err(unsupported(api, Gdi32Case::ColorSpaceOtherSize));
    }
    if size < form.color_space_len() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &colorspace::log_bytes(space, form == Form::Wide)).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    if space.profiled() {
        colorspace::name_profile(ctx)?;
    }
    Ok(Reply::Return(if form == Form::Wide { size } else { 0 }))
}

/// GetObject が書くものの形 (オブジェクトから写した値)。
enum Shape {
    /// GDI のオブジェクトでない値。
    NotObject,
    /// メタファイルかその DC (GetObject は測っていない)。
    Metafile,
    /// DC。
    Dc,
    /// 消したフォント。
    DeletedFont(Box<font::Font>),
    /// ペン。
    Pen(pen::Pen),
    /// フォント。
    Font(Box<font::Font>),
    /// 論理パレットの項目。
    Palette(Vec<u32>),
    /// ブラシ。
    Brush(Brush),
    /// 色空間。
    ColorSpace(ColorSpace),
    /// 領域。
    Region,
    /// 既定のビットマップ。
    DefaultBitmap,
    /// DIB の BITMAP の 6 語と、4・8 ビットでない DIB なら DIBSECTION の残りの 15 語 ([`dib_section_rest`])。
    Bitmap([u32; 6], Option<[u32; 15]>),
    /// 装置のビットマップの BITMAP の 6 語。
    Device([u32; 6]),
}

/// 4・8 ビットでない DIB の DIBSECTION の BITMAP より後の 15 語: BITMAPINFOHEADER (大きさ 40、幅、正の高さ、planes 1 とビット数、
/// 圧縮、行の幅と高さの積、解像度 0、色の数と重要な色の数 (どちらも 1 ビットは 2、色表の無いものは 0。1 ビットは Windows 実機
/// guest/bufwindow.golden の mono、作るときの色の数を写さない))、dsBitfields、dshSection (NULL)、dsOffset (0)。16 ビットは
/// BI_RGB で作っても BI_BITFIELDS とそのマスクで答える (Windows 実機 guest/dibpal.golden: 作るときの解像度と重要な色の数は
/// 写さない)。
///
/// # 契約
/// - 拒む: 4 ビットと 8 ビット (色の数の答えを測っていない) なら `None` @kani(gdi_dib_section_rest)
/// - 後: 上の 15 語 @test(sake::guests dibpal::the_default_host_matches_windows) @kani(gdi_dib_section_rest)
///
/// 篩型で絞らない: 幅・高さ・行の幅はどの値でも (行の幅と高さの積は 32 ビットで回る)
#[must_use]
pub(super) fn dib_section_rest(depth: Depth, width: u32, height: u32, stride: u32) -> Option<[u32; 15]> {
    let (compression, fields, used) = match depth {
        Depth::Indexed4 | Depth::Indexed8 => return None,
        Depth::Indexed1 => (BI_RGB, [0, 0, 0], 2),
        Depth::Rgb555 => (BI_BITFIELDS, Masks::RGB555.words(), 0),
        Depth::Rgb565 => (BI_BITFIELDS, Masks::RGB565.words(), 0),
        Depth::Rgb24 | Depth::Rgb32 => (BI_RGB, [0, 0, 0], 0),
    };
    let [red, green, blue] = fields;
    Some([40, width, height, u32::from(depth.bits()) << 16 | 1, compression, stride.wrapping_mul(height), 0, 0, used, used, red, green, blue, 0, 0])
}

/// オブジェクトの GetObject の形。
///
/// # 契約
/// - 後: オブジェクトから写した、GetObject が書くものの形 @test(the_stock_scenario_translated_matches_windows) @test(the_gdi_scenario_matches_windows)
fn shape_of(object: &Object) -> Shape {
    match object {
        Object::ColorSpace(_, Life::Deleted) => Shape::NotObject,
        Object::Dc(_) => Shape::Dc,
        Object::Pen(pen) => Shape::Pen(*pen),
        Object::Font(font, Life::Live) => Shape::Font(font.clone()),
        Object::Font(font, Life::Deleted) => Shape::DeletedFont(font.clone()),
        Object::Palette(entries, _) => Shape::Palette(entries.clone()),
        Object::Brush(brush) => Shape::Brush(*brush),
        Object::ColorSpace(space, Life::Live) => Shape::ColorSpace(*space),
        Object::Bitmap(Bitmap::Default, _) => Shape::DefaultBitmap,
        // 高さは向きに関わらず正 (Windows 実機)。DIB の行の幅は 4 バイトの境へ揃えた DIB の行の幅。
        Object::Bitmap(Bitmap::Dib(dib), _) => {
            let layout = dib.layout;
            Shape::Bitmap([0, layout.width(), layout.height(), layout.stride(), u32::from(layout.depth().bits()) << 16 | 1, dib.bits.get()], dib_section_rest(layout.depth(), layout.width(), layout.height(), layout.stride()))
        }
        Object::Bitmap(Bitmap::Device(bitmap), _) => Shape::Device(device::object((bitmap.width, bitmap.height), bitmap.format)),
        Object::Bitmap(Bitmap::Artwork(artwork), _) => Shape::Device(device::object((artwork.width, artwork.height), Format::Screen)),
        Object::Region(_) => Shape::Region,
        Object::MetaDc(_) | Object::Metafile(_) => Shape::Metafile,
    }
}

/// 語をゲストへ書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `words` をリトルエンディアンで `out` へ書いた @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &[u32], u32) -> Result<(), End>)]
fn write_words(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, words: &[u32], out: u32) -> Result<(), End> {
    let bytes: Vec<u8> = sake::guest::le_bytes(words);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(())
}

/// ブラシの GetObject: LOGBRUSH (型、色、ハッチ) を大きさの分まで書く。
///
/// # 契約
/// - 拒む: 1 から 7 の大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 12。他は LOGBRUSH の 12 バイトを大きさの分まで (0 なら何も) 書いて 12 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Brush, u32, u32) -> Result<Reply, End>)]
fn brush_object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, brush: Brush, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(LOGBRUSH_LEN));
    }
    if size != 0 && size < MEASURED_BRUSH {
        return Err(unsupported(api, Gdi32Case::BrushSizeBelow8));
    }
    let words = match brush {
        Brush::Solid(color) => [0, color.word(), 0],
        Brush::Hollow => [1, 0, 0],
        Brush::Hatch(color, style) => [2, color.word(), style],
        // lbHatch は、窓の外のカーネルの物の番号 (0 でないことだけを測った)。
        Brush::Tile(handle) => [ctx.dll().tile(handle).ok_or(state("ブラシの模様"))?.style, 0, handle.0],
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).zip(0..size).map(|(byte, _)| byte).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(LOGBRUSH_LEN))
}
