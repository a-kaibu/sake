//! 頂点の宣言 (IDirect3DVertexDeclaration9) と頂点の形 (SetFVF・GetFVF)。
//!
//! 実機 (guest/d3d9own.golden): SetFVF は同じ並びの宣言を据え、GetVertexDeclaration はその宣言を見せる参照 0 のオブジェクトから渡す。0 の
//! SetFVF は、最後に据えたのが宣言 (NULL も) なら何も変えず、他は要素の無い宣言を据える ([`Layout`])。NULL の SetVertexDeclaration は宣言も形も無くす。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags};
use super::object::counts::{pin, retain};
use sake_d3d9_core::d3d9::form::{END, Element, element_count, elements_of, form_of};
use super::image::{get_words, put_words};
use super::object::{Kind, give_child, new_object};
use super::state::{Key, Layout, layout, set_value};
use super::{D3D_OK, D3d9};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::state;

/// 頂点の宣言の要素の限り (D3DMAXDECLLENGTH)。
const MOST_ELEMENTS: usize = 64;

/// IDirect3DVertexDeclaration9 の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Declaration {
    /// 装置のオブジェクト。
    #[save(1)]
    pub(super) device: u32,
    /// 要素 (終わりを含まない)。
    #[save(2)]
    pub(super) elements: Vec<Element>,
}

/// 頂点の宣言の要素 `element` を、確かめずに受けてよいか。
///
/// # 契約
/// - 後: 流れ 0 の四の倍数の位置の、単精度か色の、普通の使い道の要素なら真 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_plain_elements)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
pub(super) fn plain_element([place, form]: Element) -> bool {
    let [stream_low, stream_high, offset_low, _] = place.to_le_bytes();
    let [kind, method, usage, _] = form.to_le_bytes();
    (stream_low, stream_high) == (0, 0) && offset_low.is_multiple_of(4) && kind <= 4 && method == 0 && usage <= 13
}

/// IDirect3DDevice9::CreateVertexDeclaration。
///
/// # 契約
/// - 拒む: 装置でない、測っていない要素か要素の数、読めない要素、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の、渡した要素を持つ新しい頂点の宣言 @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_vertex_declaration(ctx: &mut Ctx<'_, '_, D3d9>, (this, from, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateVertexDeclaration";
    ctx.dll().device(API, this.0)?;
    let mut elements = Vec::new();
    let mut at = from;
    loop {
        let element: Element = get_words(ctx, API, at.get())?;
        if element == END {
            break;
        }
        if !plain_element(element) || elements.len() >= MOST_ELEMENTS {
            return Err(unsupported(API, D3d9Case::DeclarationElement));
        }
        elements.push(element);
        at = at.checked_add(8).ok_or(unsupported(API, D3d9Case::UnreadableArgs))?;
    }
    give_child(ctx, API, this.0, Kind::Declaration(Declaration { device: this.0, elements }), out.get())
}

/// IDirect3DVertexDeclaration9::GetDeclaration。
///
/// # 契約
/// - 拒む: 頂点の宣言でないか、書けない出力先なら `End`
/// - 後: `count` に終わりを含む要素の数、`out` が NULL でなければそこに終わりまでの要素を書く @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_declaration(ctx: &mut Ctx<'_, '_, D3d9>, (this, out, count): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexDeclaration9::GetDeclaration";
    let mut words = ctx.dll().declaration(API, this.0)?.elements.as_flattened().to_vec();
    words.extend(END);
    let found = element_count(words.len()).ok_or(state("頂点の宣言の要素の数"))?;
    if out.get() != 0 {
        put_words(ctx, API, out.get(), &words)?;
    }
    put_words(ctx, API, count.get(), &[found])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetVertexDeclaration。
///
/// # 契約
/// - 拒む: 装置でないか、NULL でも頂点の宣言でもないものなら `End`
/// - 後: 宣言が据わり、GetFVF の形は同じ並びの形 (無ければ 0)。NULL なら宣言も形も無い @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の宣言を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_vertex_declaration(ctx: &mut Ctx<'_, '_, D3d9>, (this, declaration): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetVertexDeclaration";
    let form = if declaration.0 == 0 { 0 } else { form_of(&ctx.dll().declaration(API, declaration.0)?.elements) };
    set_value(ctx, API, this.0, Key::Layout, Layout::Declared { declaration: declaration.0, form }.words().as_slice().into())?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `this` の、頂点の形 `fvf` と同じ並びの宣言のオブジェクト。無ければ作る。
///
/// # 契約
/// - 拒む: 装置でない、並びを測っていない形、尽きた資源なら `api` の `End`
/// - 後: 装置が留めている、`fvf` の要素を持つ宣言 @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で止まる
///
/// 篩型で絞らない: 形はどの値でも (並びの無い形は拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<u32, End>)]
fn implied(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, fvf: u32) -> Result<u32, End> {
    if let Some(known) = ctx.dll().device(api, this)?.implied.get(&fvf) {
        return Ok(*known);
    }
    let elements = elements_of(fvf).ok_or(unsupported(api, D3d9Case::VertexForm))?;
    let made = new_object(ctx, 0, Kind::Declaration(Declaration { device: this, elements }))?;
    pin(ctx.dll_mut(), api, made)?;
    ctx.dll_mut().device_mut(api, this)?.implied.insert(fvf, made);
    Ok(made)
}

/// IDirect3DDevice9::GetVertexDeclaration。
///
/// # 契約
/// - 拒む: 装置でない、並びを測っていない形、書けない出力先、尽きた資源なら `End`
/// - 後: 据えた宣言か、SetFVF の形の宣言か、どちらも無ければ NULL を書き、その参照が一つ増える @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_vertex_declaration(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetVertexDeclaration";
    let shown = match layout(&ctx.dll().device(API, this.0)?.state)? {
        Layout::Unset => 0,
        Layout::Declared { declaration, .. } => declaration,
        Layout::Form(form) => implied(ctx, API, this.0, form)?,
    };
    if shown != 0 {
        retain(ctx.dll_mut(), API, shown)?;
    }
    put_words(ctx, API, out.get(), &[shown])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetFVF。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 頂点の形が `fvf` で、据えた宣言は無くなる。0 なら、最後に据えたのが宣言 (NULL も) ならそのまま、他は要素の無い宣言。D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 据え替えた後で前の宣言を消す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn set_fvf(ctx: &mut Ctx<'_, '_, D3d9>, (this, fvf): (ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetFVF";
    if fvf.0 != 0 || !matches!(layout(&ctx.dll().device(API, this.0)?.state)?, Layout::Declared { .. }) {
        set_value(ctx, API, this.0, Key::Layout, Layout::Form(fvf.0).words().as_slice().into())?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetFVF。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 今の頂点の形 (宣言と同じ形が無ければ 0) @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_fvf(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetFVF";
    let form = layout(&ctx.dll().device(API, this.0)?.state)?.form();
    put_words(ctx, API, out.get(), &[form])?;
    Ok(Reply::Return(D3D_OK))
}
