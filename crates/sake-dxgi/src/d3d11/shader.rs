//! シェーダと頂点の並び (ID3D11InputLayout) を作り、文脈に結び付ける方法。

use sake_save::Save;
use std::rc::Rc;

use sake::win::args::{ComObject, DataLength};
use super::Kind as Child;
use super::bind::{Slot, attach};
use super::create::failed;
use sake_d3d11_core::describe::{Refused, Unmeasured};
use sake_d3d11_core::dxbc::{Input, Stage, parse, signature};
use sake_d3d11_core::formats::support;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, make, put};
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;
use sake_raster::shading::program::Recipe;
use sake_raster::shading::program::reader;

/// D3D11_FORMAT_SUPPORT_IA_VERTEX_BUFFER。
const VERTEX: u32 = 2;
/// 前の要素の後ろに続ける位置 (D3D11_APPEND_ALIGNED_ELEMENT)。
const APPEND: u32 = u32::MAX;
/// 頂点バッファの口の数。
const SLOTS: u32 = 32;
/// 測った要素の数の上限。
const MOST_ELEMENTS: u32 = 32;

/// 読む意味の名前の長さの上限。
const LONGEST_NAME: usize = 256;

/// 作ったシェーダ。
#[derive(Debug, Save)]
pub(crate) struct Shader {
    /// 段。
    #[save(1)]
    pub(crate) stage: Stage,
    /// 実行できる命令。答えを確かめていない命令があれば `None` (描くときに止まる)。
    #[save(2)]
    pub(super) code: Option<Rc<Recipe>>,
}

/// 頂点の並びの、入力のレジスタに写す一つの要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Place {
    /// 入力のレジスタ。
    #[save(1)]
    pub(super) register: usize,
    /// DXGI_FORMAT。
    #[save(2)]
    pub(super) format: u32,
    /// 頂点バッファの口。
    #[save(3)]
    pub(super) slot: u32,
    /// 頂点の中の位置。
    #[save(4)]
    pub(super) offset: u32,
    /// D3D11_INPUT_CLASSIFICATION。
    #[save(5)]
    pub(super) class: u32,
}

/// ゲストの DXBC を `read` で読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 良い入れ物なら読んだ物、NULL と誤った入れ物は `Ok(None)` @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (Va, DataLength), fn(&[u8]) -> Option<T>) -> Result<Option<T>, End>)]
fn program<T>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (code, size): (Va, DataLength), read: fn(&[u8]) -> Option<T>) -> Result<Option<T>, End> {
    if code.get() == 0 || size.0 < 4 {
        return Ok(None);
    }
    let len = usize::try_from(size.0).map_err(|_| unsupported(api, D3d11Case::BadPointer))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), code, len).or_unsupported(api, D3d11Case::BadPointer)?;
    Ok(read(&bytes))
}

/// 段 `stage` のシェーダを作る。
///
/// # 契約
/// - 拒む: 装置でない、クラスの結び付き、測っていない段か版、読み書きできない番地なら `End`
/// - 後: 段の合う良い入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, code, size, linkage, out): (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    if linkage.0 != 0 {
        return Err(unsupported(api, D3d11Case::ClassLinkage));
    }
    let Some(found) = program(ctx, api, (code, size), parse)?.filter(|found| found.stage == stage) else {
        return failed(ctx, api, out.get(), Refused::Bad);
    };
    if found.model > (5, 0) {
        return Err(unsupported(api, D3d11Case::ShaderModel));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let code = stage.drawn().and_then(|stage| reader::parse(stage, &found.words)).map(Rc::new);
    let made = make(ctx, Kind::Child(Child::Shader(Shader { stage, code })), vec![device], Vec::new())?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreateVertexShader。
///
/// # 契約
/// - 拒む: 装置でない、測っていない版、読み書きできない番地なら `End`
/// - 後: 良い頂点シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_vertex_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateVertexShader", Stage::Vertex, args)
}

/// ID3D11Device::CreateHullShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_hull_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateHullShader", Stage::Hull, args)
}

/// ID3D11Device::CreateDomainShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_domain_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateDomainShader", Stage::Domain, args)
}

/// ID3D11Device::CreateGeometryShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_geometry_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateGeometryShader", Stage::Geometry, args)
}

/// ID3D11Device::CreatePixelShader。
///
/// # 契約
/// - 拒む: 装置でない、測っていない版、読み書きできない番地なら `End`
/// - 後: 良い画素シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreatePixelShader", Stage::Pixel, args)
}

/// ID3D11Device::CreateComputeShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_compute_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateComputeShader", Stage::Compute, args)
}

/// D3D11_INPUT_ELEMENT_DESC。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Element {
    /// 意味の名前。
    name: Vec<u8>,
    /// 意味の番号。
    index: u32,
    /// DXGI_FORMAT。
    format: u32,
    /// 頂点バッファの口。
    slot: u32,
    /// 頂点の中の位置。
    offset: u32,
    /// D3D11_INPUT_CLASSIFICATION。
    class: u32,
    /// 実体ごとの進み方。
    rate: u32,
}

impl Element {
    /// 一つの要素が単独で正しいか。
    ///
    /// # 契約
    /// - 後: 頂点バッファの形で、口が 32 未満、位置が 4 と形の大きさの小さい方の倍数、頂点ごとなら進み方が 0 なら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    fn sound(&self) -> bool {
        let step = sake_d3d11_core::unit::unit(self.format).map_or(4, |unit| unit.bytes.min(4));
        support(self.format) & VERTEX != 0
            && self.slot < SLOTS
            && (self.offset == APPEND || self.offset.is_multiple_of(step))
            && matches!((self.class, self.rate), (0, 0) | (1, _))
    }

    /// 同じ口の要素どうしの進め方が合うか。
    ///
    /// # 契約
    /// - 後: 口が違うか、頂点ごとか実体ごとかと進み方が同じなら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    const fn agrees(&self, other: &Element) -> bool {
        self.slot != other.slot || self.class == other.class && self.rate == other.rate
    }

    /// 同じ意味か。
    ///
    /// # 契約
    /// - 後: 名前が大文字と小文字を区別せずに同じで、番号も同じなら真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    fn means(&self, name: &[u8], index: u32) -> bool {
        self.index == index && self.name.eq_ignore_ascii_case(name)
    }
}

/// 頂点の並びがシェーダの入力に合うか。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、同じ意味が二つある並びと、同じ口で進み方だけが違う並びは `Unmeasured`
/// - 後: 頂点シェーダの、頂点バッファから来る入力の全てに要素がある @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどれでも (比べるだけ)
fn matching(inputs: &[Input], elements: &[Element]) -> Result<(), Refused> {
    let mut filled = true;
    for input in inputs {
        match source(input.system) {
            Source::Vertex => filled &= elements.iter().any(|element| element.means(&input.name, input.index)),
            Source::Counter => {}
            Source::Position => return Err(Refused::Bad),
            Source::Unmeasured => return Err(Refused::Unmeasured(Unmeasured::LayoutElements)),
        }
    }
    if !elements.iter().all(Element::sound) || !filled {
        return Err(Refused::Bad);
    }
    for (at, element) in elements.iter().enumerate() {
        for other in elements.iter().take(at) {
            if !element.agrees(other) && element.class != other.class {
                return Err(Refused::Bad);
            }
            if !element.agrees(other) || element.means(&other.name, other.index) {
                return Err(Refused::Unmeasured(Unmeasured::LayoutElements));
            }
        }
    }
    Ok(())
}

/// 頂点シェーダの入力の値の出どころ。
enum Source {
    /// 頂点バッファ (要素が要る)。
    Vertex,
    /// 装置が数える番号 (SV_VertexID・SV_PrimitiveID・SV_InstanceID)。
    Counter,
    /// SV_Position。画素の段の署名にだけ出て、Windows は並びを作らない (guest/d3d11shader.golden の signature-pixel)。
    Position,
    /// ほかのシステムの値。
    Unmeasured,
}

/// 入力の並びのシステムの値の番号 `system` (D3D_NAME) の出どころ。
///
/// # 契約
/// - 後: 0 は頂点バッファ、6・7・8 は装置の番号、1 は SV_Position、他は測っていない値 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (分けるだけ)
const fn source(system: u32) -> Source {
    match system {
        0 => Source::Vertex,
        6..=8 => Source::Counter,
        1 => Source::Position,
        _ => Source::Unmeasured,
    }
}

/// ゲストの要素の並びを読む。
///
/// # 契約
/// - 拒む: 読めない番地か、32 より多い要素か 256 バイト以上の名前なら `End`
/// - 後: 並びの順の要素 @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Vec<Element>, End>)]
fn read_elements(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, elements: u32, many: u32) -> Result<Vec<Element>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    if many > MOST_ELEMENTS {
        return Err(unsupported(api, D3d11Case::LayoutElements));
    }
    let mut found = Vec::new();
    for at in 0..many {
        let entry = at.checked_mul(28).and_then(|at| elements.checked_add(at)).ok_or_else(bad)?;
        let [name, index, format, slot, offset, class, rate]: [u32; 7] = abi::read_value(ctx.process(), ctx.env(), Va::new(entry)).or_unsupported(api, D3d11Case::BadPointer)?;
        let name = abi::read_c_string(ctx.process(), ctx.env(), Va::new(name), LONGEST_NAME).or_unsupported(api, D3d11Case::BadPointer)?;
        let name = name.ok_or(unsupported(api, D3d11Case::LayoutElements))?;
        found.push(Element { name, index, format, slot, offset, class, rate });
    }
    Ok(found)
}

/// 要素 `elements` のうち、シェーダの入力に写すもの。
///
/// # 契約
/// - 前: `matching` が受けた並び @caller
/// - 後: 入力ごとの要素。位置の決まっていない要素は、同じ口の前の要素の後ろの、4 と形の大きさの小さい方の倍数 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどれでも (写すだけ)
#[flux_rs::spec(fn(&[Input], &[Element]) -> Vec<Place>)]
fn places(inputs: &[Input], elements: &[Element]) -> Vec<Place> {
    let mut ends = std::collections::BTreeMap::new();
    let mut found = Vec::new();
    for element in elements {
        let size = sake_d3d11_core::unit::unit(element.format).map_or(4, |unit| unit.bytes);
        let end = ends.entry(element.slot).or_insert(0u32);
        let offset = if element.offset == APPEND { end.next_multiple_of(size.clamp(1, 4)) } else { element.offset };
        *end = offset.saturating_add(size);
        for input in inputs {
            if input.system == 0 && element.means(&input.name, input.index) {
                found.push(Place { register: input.register, format: element.format, slot: element.slot, offset, class: element.class });
            }
        }
    }
    found
}

/// ID3D11Device::CreateInputLayout。
///
/// # 契約
/// - 拒む: 装置でない、測っていない並び、読み書きできない番地なら `End`
/// - 後: 頂点シェーダの入力に合う並びなら参照 1 の並びで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn create_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, elements, many, code, size, out): (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateInputLayout";
    let device = ctx.dll().device(API, this.0)?.0;
    let elements = read_elements(ctx, API, elements.get(), many.0)?;
    let checked = program(ctx, API, (code, size), signature)?.ok_or(Refused::Bad).and_then(|inputs| matching(&inputs, &elements).map(|()| places(&inputs, &elements)));
    let places = match checked {
        Ok(places) => places,
        Err(refused) => return failed(ctx, API, out.get(), refused),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let made = make(ctx, Kind::Child(Child::Layout(Rc::new(places))), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 段 `stage` のシェーダを結び付ける。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 段の口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, shader, _, many): (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    if many.0 != 0 {
        return Err(unsupported(api, D3d11Case::ClassLinkage));
    }
    let new = if shader.0 == 0 {
        None
    } else {
        let id = ctx.dll().id(api, shader.0)?;
        if !matches!(ctx.dll().object(id)?.kind, Kind::Child(Child::Shader(ref of)) if of.stage == stage) {
            return Err(unsupported(api, D3d11Case::NotShader));
        }
        Some(id)
    };
    attach(ctx, context, Slot::Shader(stage), new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 頂点シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn vs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::VSSetShader", Stage::Vertex, args)
}

/// ID3D11DeviceContext::HSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 外殻シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn hs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::HSSetShader", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 領域シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn ds_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::DSSetShader", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 形のシェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn gs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::GSSetShader", Stage::Geometry, args)
}

/// ID3D11DeviceContext::PSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 画素シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn ps_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::PSSetShader", Stage::Pixel, args)
}

/// ID3D11DeviceContext::CSSetShader。
///
/// # 契約
/// - 拒む: 文脈でない、段の違うシェーダ、クラスの実体なら `End`
/// - 後: 計算シェーダの口がシェーダ (NULL なら空) @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn cs_set_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, ComObject, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "ID3D11DeviceContext::CSSetShader", Stage::Compute, args)
}

/// 段 `stage` のシェーダを書く。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: シェーダの主な面 (参照を一つ増やす) か NULL を書き、数の番地があれば 0 を書く。クラスの実体の並びには触らない @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, (this, out, _, many): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let context = ctx.dll().context(api, this.0)?;
    super::bind::hand(ctx, api, context, Slot::Shader(stage), out.get())?;
    if many.get() != 0 {
        put(ctx, api, many.get(), &0u32.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::VSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた頂点シェーダを書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn vs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::VSGetShader", Stage::Vertex, args)
}

/// ID3D11DeviceContext::PSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた画素シェーダを書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ps_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::PSGetShader", Stage::Pixel, args)
}

/// ID3D11DeviceContext::HSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた外殻シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn hs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::HSGetShader", Stage::Hull, args)
}

/// ID3D11DeviceContext::DSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた領域シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn ds_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::DSGetShader", Stage::Domain, args)
}

/// ID3D11DeviceContext::GSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた形のシェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::GSGetShader", Stage::Geometry, args)
}

/// ID3D11DeviceContext::CSGetShader。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた計算シェーダを書く @test(sake::guests d3d11stages::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cs_get_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    get(ctx, "ID3D11DeviceContext::CSGetShader", Stage::Compute, args)
}

/// ID3D11DeviceContext::IASetInputLayout。
///
/// # 契約
/// - 拒む: 文脈と頂点の並びでなければ `End`
/// - 後: 頂点の並びの口がその物 (NULL なら空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の物を手放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn ia_set_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, layout): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IASetInputLayout";
    let context = ctx.dll().context(API, this.0)?;
    let new = if layout.0 == 0 { None } else { Some(ctx.dll().id(API, layout.0)?) };
    if let Some(id) = new
        && !matches!(ctx.dll().object(id)?.kind, Kind::Child(Child::Layout(_)))
    {
        return Err(unsupported(API, D3d11Case::NotShader));
    }
    attach(ctx, context, Slot::Layout, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::IAGetInputLayout。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: 結び付けた並びの主な面 (参照を一つ増やす) か NULL を書く @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn ia_get_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::IAGetInputLayout";
    let context = ctx.dll().context(API, this.0)?;
    super::bind::hand(ctx, API, context, Slot::Layout, out.get())?;
    Ok(Reply::Return(0))
}
