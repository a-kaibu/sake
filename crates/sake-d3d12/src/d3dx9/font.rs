//! ID3DXFont の表の行と、装置と GDI への頼み。処理は [`sake_d3dx9_core::font`] にある。

use core::fmt::Debug;

use kome::Resource;
use sake::end::End;
use sake::win::error::WinError;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3dx9_core::font::{Font, Held};
use sake_d3dx9_core::font::atlas::Raster;
use sake_d3dx9_core::font::operation::preload::{GetGlyphData, PreloadCharacters, PreloadGlyphs, PreloadTextA, PreloadTextW};
use sake_d3dx9_core::font::operation::object::{AddRef, GetDc, GetDescA, GetDescW, GetDevice, GetTextMetricsA, GetTextMetricsW, OnLostDevice, OnResetDevice, QueryInterface, Release};
use sake_d3dx9_core::font::operation::draw::{DrawTextA, DrawTextW, Measures, kern};
use sake_d3dx9_core::font::text::layout::Letter;
use sake_d3dx9_core::font::operation::create::{CreateA, CreateIndirectA, CreateIndirectW, CreateW};
use sake_d3dx9_core::font::operation::{Answered, FontCase, Request, Screen, Scripted};
use sake_d3dx9_core::sprite::operation::{Method, script};
use sake_gdi32::text::font::held::HeldFont;
use sake_save::Save;

use super::{D3dx9, needs};
use super::sprite::{ID3DXSPRITE, answered, invoke};
use sake_gdi32::text::font::held::glyphs::GlyphIndex;

/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;

/// 借りる状態。
fn screen<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Screen<'a> {
    let page = ctx.core().code_page;
    let process = ctx.process();
    let floats = needs::floats(ctx, "ID3DXFont").ok();
    let (d3dx9, _, env) = ctx.parts();
    Screen { fonts: &mut d3dx9.fonts, sprites: &mut d3dx9.sprites, floats, guest: Guest::new(env, process), page }
}

/// 装置を呼ぶ番地と引数が 32 ビットなので、32 ビットのプログラムの関数。
macro_rules! narrow {
    ($name:literal, $operation:ty) => {
        Api { widths: Widths::Narrow, ..api!(D3dx9, $name, step(screen) $operation) }
    };
}

/// 仮想関数の並びは d3dx9core.h の宣言の順。
pub(in crate::d3dx9) static ID3DXFONT: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXFont",
    slots: &[
        Slot::Api(narrow!("ID3DXFont::QueryInterface", Scripted<QueryInterface>)),
        Slot::Api(narrow!("ID3DXFont::AddRef", Scripted<AddRef>)),
        Slot::Api(narrow!("ID3DXFont::Release", Scripted<Release>)),
        Slot::Api(narrow!("ID3DXFont::GetDevice", Scripted<GetDevice>)),
        Slot::Api(narrow!("ID3DXFont::GetDescA", Scripted<GetDescA>)),
        Slot::Api(narrow!("ID3DXFont::GetDescW", Scripted<GetDescW>)),
        Slot::Api(narrow!("ID3DXFont::GetTextMetricsA", Scripted<GetTextMetricsA>)),
        Slot::Api(narrow!("ID3DXFont::GetTextMetricsW", Scripted<GetTextMetricsW>)),
        Slot::Api(narrow!("ID3DXFont::GetDC", Scripted<GetDc>)),
        Slot::Api(narrow!("ID3DXFont::GetGlyphData", Scripted<GetGlyphData>)),
        Slot::Api(narrow!("ID3DXFont::PreloadCharacters", Scripted<PreloadCharacters>)),
        Slot::Api(narrow!("ID3DXFont::PreloadGlyphs", Scripted<PreloadGlyphs>)),
        Slot::Api(narrow!("ID3DXFont::PreloadTextA", Scripted<PreloadTextA>)),
        Slot::Api(narrow!("ID3DXFont::PreloadTextW", Scripted<PreloadTextW>)),
        Slot::Api(narrow!("ID3DXFont::DrawTextA", Scripted<DrawTextA>)),
        Slot::Api(narrow!("ID3DXFont::DrawTextW", Scripted<DrawTextW>)),
        Slot::Api(narrow!("ID3DXFont::OnLostDevice", Scripted<OnLostDevice>)),
        Slot::Api(narrow!("ID3DXFont::OnResetDevice", Scripted<OnResetDevice>)),
    ],
};

/// 実装している d3dx9 の関数。
pub(in crate::d3dx9) static APIS: [Api; 4] = [
    narrow!("D3DXCreateFontA", Scripted<CreateA>),
    narrow!("D3DXCreateFontW", Scripted<CreateW>),
    narrow!("D3DXCreateFontIndirectA", Scripted<CreateIndirectA>),
    narrow!("D3DXCreateFontIndirectW", Scripted<CreateIndirectW>),
];

/// `font` の GDI のフォントと DC。
const fn held(font: Held) -> HeldFont {
    HeldFont { dc: font.dc, font: font.handle }
}

/// 字の画素と寸法。
fn raster(ctx: &mut Ctx<'_, '_, D3dx9>, font: Held, glyph: u16) -> Option<Raster> {
    let gdi = &ctx.under_mut().gdi;
    let line = gdi.held_line(held(font))?;
    let outline = gdi.held_glyph_box(held(font), GlyphIndex(glyph))?;
    let pixels = gdi.held_glyph_pixels(held(font), GlyphIndex(glyph))?;
    Some(Raster {
        size: [u16::try_from(outline.size.width).ok()?, u16::try_from(outline.size.height).ok()?],
        origin: [i16::try_from(outline.origin.x).ok()?, i16::try_from(outline.origin.y).ok()?],
        line: [u16::try_from(line.height).ok()?, u16::try_from(line.ascent).ok()?],
        area: [pixels.area.left, pixels.area.top, pixels.area.right, pixels.area.bottom],
        levels: pixels.levels,
    })
}

/// 文字ごとの字の番号と送り幅と、行の寸法。詰め幅は `runs` の並びの中で足す。
fn measures(ctx: &mut Ctx<'_, '_, D3dx9>, font: Held, units: &[u16], runs: &[[usize; 2]]) -> Option<Measures> {
    let gdi = &ctx.under_mut().gdi;
    let line = gdi.held_line(held(font))?;
    let mut letters = units.iter().map(|unit| Some(Letter { glyph: gdi.held_glyph_index(held(font), *unit)?.0, advance: gdi.held_advance(held(font), *unit)? })).collect::<Option<Vec<_>>>()?;
    let own = letters.iter().map(|letter| letter.advance).collect();
    for &[start, end] in runs {
        let run = letters.get_mut(start..end)?;
        let glyphs: Vec<u16> = run.iter().map(|letter| letter.glyph).collect();
        kern(run, &gdi.held_kerns(held(font), &glyphs)?);
    }
    let overhangs = gdi.held_overhangs(held(font), units)?;
    Some(Measures { letters, own, overhangs, height: line.height, average: line.average })
}

/// GDI のフォントを作って、COM のオブジェクトにする。
fn publish(ctx: &mut Ctx<'_, '_, D3dx9>, mut font: Font) -> Result<u32, End> {
    let page = ctx.core().code_page;
    let made = ctx.under_mut().gdi.hold_font(&font.desc.logfont(), page).ok_or(End::Limit(Resource::Objects))?;
    (font.dc, font.handle) = (made.dc, made.font);
    let object = ctx.com_object(&ID3DXFONT)?;
    ctx.dll_mut().fonts.adopt(object, font);
    // テクスチャの要件を確かめた後と同じ最後のエラー (guest/d3dxtexpath.golden)。
    ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    Ok(object)
}

/// TEXTMETRIC のバイトを読む。
fn metrics(ctx: &mut Ctx<'_, '_, D3dx9>, font: &Font, ansi: bool) -> Result<Vec<u8>, End> {
    let page = ctx.core().code_page;
    let gdi = &ctx.under_mut().gdi;
    let bytes = if ansi { gdi.held_metrics_ansi(held(font.held()), page) } else { gdi.held_metrics(held(font.held()), page).map(Vec::from) };
    bytes.ok_or(state(FontCase::NoMetrics.name()))
}

impl Carry<D3dx9> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<Answered, N>, End> {
        let method = match self {
            Request::Call(method) => method,
            Request::Publish(font) => {
                let result = publish(ctx, *font)?;
                return Ok(Carried::Now(Answered { result, ..Answered::default() }, keep));
            }
            Request::Metrics { font, ansi } => {
                let bytes = metrics(ctx, &font, ansi)?;
                return Ok(Carried::Now(Answered { result: 1, contents: vec![bytes], ..Answered::default() }, keep));
            }
            Request::Indices { held: font, units } => {
                let gdi = &ctx.under_mut().gdi;
                let found: Option<Vec<[u8; 2]>> = units.iter().map(|unit| gdi.held_glyph_index(held(font), *unit).map(|GlyphIndex(glyph)| glyph.to_le_bytes())).collect();
                let bytes = found.ok_or(state(FontCase::NoGlyph.name()))?.concat();
                return Ok(Carried::Now(Answered { contents: vec![bytes], ..Answered::default() }, keep));
            }
            Request::Shape { held: font, units, runs } => {
                let read = measures(ctx, font, &units, &runs).ok_or(state(FontCase::UnmeasuredText.name()))?;
                return Ok(Carried::Now(Answered { measures: Some(read), ..Answered::default() }, keep));
            }
            Request::Sprite { this, sprite } => {
                let object = ctx.com_object(&ID3DXSPRITE)?;
                let d3dx9 = ctx.dll_mut();
                d3dx9.sprites.adopt(object, *sprite);
                if let Some(font) = d3dx9.fonts.each.get_mut(&this) {
                    font.sprite = object;
                }
                script::pop(&mut d3dx9.sprites, object).map(|(method, _)| method).ok_or(state("作ったばかりのスプライトに呼ぶものが無い"))?
            }
            Request::Raster { held: font, glyph } => {
                let made = raster(ctx, font, glyph).ok_or(state(FontCase::NoGlyph.name()))?;
                return Ok(Carried::Now(Answered { raster: Some(made), ..Answered::default() }, keep));
            }
            Request::Close { object, font } => {
                ctx.under_mut().gdi.drop_held(held(font.held()));
                Method { object: font.device, slot: RELEASE, args: Vec::new(), frees: Some(object) }
            }
        };
        invoke(ctx, method, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        let back = answered(arrived)?;
        Ok(Answered { result: back.result, contents: back.contents, ..Answered::default() })
    }
}
