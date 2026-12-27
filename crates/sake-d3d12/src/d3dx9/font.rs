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
use sake_d3dx9_core::font::Font;
use sake_d3dx9_core::font::operation::object::{AddRef, GetDc, GetDescA, GetDescW, GetDevice, GetTextMetricsA, GetTextMetricsW, OnLostDevice, OnResetDevice, QueryInterface, Release};
use sake_d3dx9_core::font::operation::{Answered, CreateA, CreateIndirectA, CreateIndirectW, CreateW, FontCase, Request, Screen, Scripted};
use sake_d3dx9_core::sprite::operation::Method;
use sake_gdi32::text::font::held::HeldFont;
use sake_save::Save;

use super::D3dx9;
use super::sprite::invoke;

/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;

/// 借りる状態。
fn screen<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Screen<'a> {
    let page = ctx.core().code_page;
    let process = ctx.process();
    let (d3dx9, _, env) = ctx.parts();
    Screen { fonts: &mut d3dx9.fonts, guest: Guest::new(env, process), page }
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
        Slot::Missing("ID3DXFont::GetGlyphData"),
        Slot::Missing("ID3DXFont::PreloadCharacters"),
        Slot::Missing("ID3DXFont::PreloadGlyphs"),
        Slot::Missing("ID3DXFont::PreloadTextA"),
        Slot::Missing("ID3DXFont::PreloadTextW"),
        Slot::Missing("ID3DXFont::DrawTextA"),
        Slot::Missing("ID3DXFont::DrawTextW"),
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
const fn held(font: &Font) -> HeldFont {
    HeldFont { dc: font.dc, font: font.handle }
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
    let bytes = if ansi { gdi.held_metrics_ansi(held(font), page) } else { gdi.held_metrics(held(font), page).map(Vec::from) };
    bytes.ok_or(state(FontCase::NoMetrics.name()))
}

impl Carry<D3dx9> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<Answered, N>, End> {
        let method = match self {
            Request::Call(method) => method,
            Request::Publish(font) => {
                let result = publish(ctx, *font)?;
                return Ok(Carried::Now(Answered { result, contents: Vec::new() }, keep));
            }
            Request::Metrics { font, ansi } => {
                let bytes = metrics(ctx, &font, ansi)?;
                return Ok(Carried::Now(Answered { result: 1, contents: vec![bytes] }, keep));
            }
            Request::Close { object, font } => {
                ctx.under_mut().gdi.drop_held(held(&font));
                Method { object: font.device, slot: RELEASE, args: Vec::new(), frees: Some(object) }
            }
        };
        invoke(ctx, method, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        match arrived {
            Arrived::Returned(result, contents) => Ok(Answered { result, contents: contents.to_vec() }),
            Arrived::Woken(_) => Err(state("装置の呼び出しの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
