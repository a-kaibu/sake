//! シェーダと入力の並びを作る。
use sake_d3d11_core::cases::D3d11CoreCase;
use super::*;

/// ゲストの DXBC を `read` で読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 良い入れ物なら読んだ物、NULL と誤った入れ物は `Ok(None)` @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (Va, DataLength), fn(&[u8]) -> Option<T>) -> Result<Option<T>, End>)]
pub(super) fn program<T>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (code, size): (Va, DataLength), read: fn(&[u8]) -> Option<T>) -> Result<Option<T>, End> {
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
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Stage, Face, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, stage: Stage, shown: Face, (this, code, size, linkage, out): (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    let (device, state) = ctx.dll().device(api, this.0)?;
    let level = state.level();
    // 同じ装置の結び付きは、インターフェイスの無いシェーダの作成を変えない (guest/d3d11linkage.golden)。
    if linkage.0 != 0 {
        ctx.dll().linkage(api, linkage.0, device)?;
    }
    let Some(found) = program(ctx, api, (code, size), parse)?.filter(|found| found.stage == stage) else {
        return failed(ctx, api, out.get(), Refused::Bad);
    };
    // ID3D10Device は装置の段の版まで。
    if shown != Face::Main && found.model > shader_model(level) {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    if found.model > (5, 0) {
        return Err(unsupported(api, D3d11Case::ShaderModel));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let code = stage.runs().and_then(|stage| reader::parse(stage, &found.words)).map(Rc::new);
    let made = make_shown(ctx, Kind::Child(Child::Shader(Shader { stage, code })), vec![device], Vec::new(), shown)?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CreateVertexShader。
///
/// # 契約
/// - 拒む: 装置でない、測っていない版、読み書きできない番地なら `End`
/// - 後: 良い頂点シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_vertex_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateVertexShader", Stage::Vertex, Face::Main, args)
}

/// ID3D11Device::CreateHullShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_hull_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateHullShader", Stage::Hull, Face::Main, args)
}

/// ID3D11Device::CreateDomainShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_domain_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateDomainShader", Stage::Domain, Face::Main, args)
}

/// ID3D11Device::CreateGeometryShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_geometry_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateGeometryShader", Stage::Geometry, Face::Main, args)
}

/// ID3D11Device::CreatePixelShader。
///
/// # 契約
/// - 拒む: 装置でない、測っていない版、読み書きできない番地なら `End`
/// - 後: 良い画素シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_pixel_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreatePixelShader", Stage::Pixel, Face::Main, args)
}

/// ID3D11Device::CreateComputeShader。
///
/// # 契約
/// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地なら `End`
/// - 後: 他の段の入れ物は E_INVALIDARG で NULL @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_compute_shader(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, ComObject, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D11Device::CreateComputeShader", Stage::Compute, Face::Main, args)
}

/// ID3D11Device::CreateInputLayout。
///
/// # 契約
/// - 拒む: 装置でない、測っていない並び、読み書きできない番地なら `End`
/// - 後: 頂点シェーダの入力に合う並びなら参照 1 の並びで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_input_layout(ctx: &mut Ctx<'_, '_, Dxgi>, (this, elements, many, code, size, out): (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End> {
    layout(ctx, "ID3D11Device::CreateInputLayout", Face::Main, (this, elements, many, code, size, out))
}

/// ID3D10Device1::CreateVertexShader (クラスの結び付きの引数が無い)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_vertex_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, code, size, out): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D10Device1::CreateVertexShader", Stage::Vertex, Face::D3d10VertexShader, (this, code, size, ComObject(0), out))
}

/// ID3D10Device1::CreateGeometryShader (クラスの結び付きの引数が無い)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_geometry_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, code, size, out): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D10Device1::CreateGeometryShader", Stage::Geometry, Face::D3d10GeometryShader, (this, code, size, ComObject(0), out))
}

/// ID3D10Device1::CreatePixelShader (クラスの結び付きの引数が無い)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_pixel_shader10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, code, size, out): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    create(ctx, "ID3D10Device1::CreatePixelShader", Stage::Pixel, Face::D3d10PixelShader, (this, code, size, ComObject(0), out))
}

/// ID3D10Device1::CreateInputLayout。
///
/// # 契約
/// - 拒む: [`create_input_layout`] の拒むもの
/// - 後: 合う並びなら D3D10 の面の並びで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_input_layout10(ctx: &mut Ctx<'_, '_, Dxgi>, args: (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End> {
    layout(ctx, "ID3D10Device1::CreateInputLayout", Face::D3d10Layout, args)
}

/// ゲストの要素の並びを読む。
///
/// # 契約
/// - 拒む: 読めない番地か、32 より多い要素か 256 バイト以上の名前なら `End`
/// - 後: 並びの順の要素 @test(sake::guests d3d11shader::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Vec<Element>, End>)]
pub(super) fn read_elements(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, elements: u32, many: u32) -> Result<Vec<Element>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    if many > MOST_ELEMENTS {
        return Err(unsupported(api, D3d11CoreCase::LayoutElements));
    }
    let mut found = Vec::new();
    for at in 0..many {
        let entry = Table { base: elements, stride: 28 }.at(at).ok_or_else(bad)?;
        let [name, index, format, slot, offset, class, rate]: [u32; 7] = abi::read_value(ctx.process(), ctx.env(), Va::new(entry)).or_unsupported(api, D3d11Case::BadPointer)?;
        let name = abi::read_c_string(ctx.process(), ctx.env(), Va::new(name), LONGEST_NAME).or_unsupported(api, D3d11Case::BadPointer)?;
        let name = name.ok_or(unsupported(api, D3d11CoreCase::LayoutElements))?;
        found.push(Element { name, index, format, slot, offset, class, rate });
    }
    Ok(found)
}

/// 頂点の並びを確かめて作り、面 `shown` で返す。
///
/// # 契約
/// - 拒む: [`create_input_layout`] の拒むもの
/// - 後: [`create_input_layout`] と同じ @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake::guests d3d10objects::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Face, (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn layout(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, shown: Face, (this, elements, many, code, size, out): (ComObject, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this.0)?.0;
    let elements = read_elements(ctx, api, elements.get(), many.0)?;
    let checked = program(ctx, api, (code, size), signature)?.ok_or(Refused::Bad).and_then(|inputs| matched(&inputs, &elements));
    let places = match checked {
        Ok(places) => places,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let made = make_shown(ctx, Kind::Child(Child::Layout(Rc::new(places))), vec![device], Vec::new(), shown)?;
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}
