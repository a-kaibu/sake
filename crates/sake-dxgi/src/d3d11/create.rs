//! 資源を作る方法 (CreateBuffer・CreateTexture1D・CreateTexture2D・CreateTexture3D)。説明の確かめ方は [`sake_d3d11_core::describe`]。

use sake::win::args::ComObject;
use super::Kind as Child;
use super::store::Memory;
use sake_d3d11_core::describe::{Refused, Unmeasured, buffer, linear, plane, volume};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET, Resource, Usage};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::needs;
use crate::dxgi::object::{Id, Kind, make, put};
use crate::dxgi::{Dxgi, E_INVALIDARG, E_OUTOFMEMORY, S_FALSE};
use sake::win::ole32::com::S_OK;
use sake_raster::shading::contents::Contents;

/// 方法 `api` の、拒む訳 `refused` の答え。
///
/// # 契約
/// - 拒む: 測っていない組は `End`
/// - 後: 説明の誤りは E_INVALIDARG、尽きた大きさは E_OUTOFMEMORY @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 訳はどれでも
pub(crate) fn code(api: &'static str, refused: Refused) -> Result<u32, End> {
    let case = match refused {
        Refused::Bad => return Ok(E_INVALIDARG),
        Refused::TooBig => return Ok(E_OUTOFMEMORY),
        Refused::Unmeasured(Unmeasured::BufferFlags) => D3d11Case::BufferFlags,
        Refused::Unmeasured(Unmeasured::TextureFlags) => D3d11Case::TextureFlags,
        Refused::Unmeasured(Unmeasured::VideoFormat) => D3d11Case::VideoFormat,
        Refused::Unmeasured(Unmeasured::HugeTexture) => D3d11Case::HugeTexture,
        Refused::Unmeasured(Unmeasured::SharedExponent) => D3d11Case::SharedExponent,
        Refused::Unmeasured(Unmeasured::LogicOp) => D3d11Case::LogicOp,
        Refused::Unmeasured(Unmeasured::ForcedSamples) => D3d11Case::ForcedSamples,
        Refused::Unmeasured(Unmeasured::LayoutElements) => D3d11Case::LayoutElements,
    };
<<<<<<< next
    [(BIND_SHADER, SHADER), (BIND_TARGET, TARGET), (BIND_DEPTH, DEPTH), (BIND_UNORDERED, UNORDERED)]
        .iter()
        .all(|(flag, bits)| bind & flag == 0 || serves(format, *bits) || spare & flag != 0)
}

/// 共通の欄を確かめ、資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 段の数を数え直した資源 (中身は空) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn texture(shape: Shape, texels: Texels, room: u32) -> Result<Resource, Refused> {
    let Texels { size, mips: asked, array, format, samples, access, misc } = texels;
    if support(format) & room == 0 {
        return Err(BAD);
    }
    let unit = unit(format).ok_or(Refused::Unmeasured(D3d11Case::VideoFormat))?;
    let usage = access.usage().ok_or(BAD)?;
    let Access { bind, cpu, .. } = access;
    let count = mips(size, asked).ok_or(BAD)?;
    let [width, height, _] = size;
    let [wide, high] = unit.block.edges();
    let known = BIND_SHADER | BIND_TARGET | BIND_DEPTH | BIND_UNORDERED;
    let odd = size.contains(&0)
        || array == 0
        || bind & (BIND_VERTEX | BIND_INDEX | BIND_CONSTANT | BIND_STREAM) != 0
        || (bind & BIND_DEPTH != 0 && bind & (BIND_TARGET | BIND_UNORDERED) != 0)
        || !bound(shape, format, bind)
        || !width.is_multiple_of(wide)
        || !height.is_multiple_of(high)
        || (usage == Usage::Dynamic && (count != 1 || array != 1))
        || (samples > 1 && (count != 1 || usage != Usage::Default || cpu != 0));
    if odd {
        return Err(BAD);
    }
    if bind & !known != 0 || cpu & !(CPU_WRITE | CPU_READ) != 0 || misc & !(MISC_MIPS | MISC_CUBE | MISC_CLAMP) != 0 {
        return Err(Refused::Unmeasured(D3d11Case::TextureFlags));
    }
    if misc & MISC_MIPS != 0 && (bind & (BIND_TARGET | BIND_SHADER) != BIND_TARGET | BIND_SHADER || !serves(format, TARGET)) {
        return Err(BAD);
    }
    let (levels, _) = layout(unit, size, count, array).ok_or(Refused::Answer(E_OUTOFMEMORY))?;
    Ok(Resource { shape, desc: Vec::new(), format, unit, mips: count, array, samples, usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels, memory: Memory::Host(Contents::default()) })
}

/// D3D11_TEXTURE1D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 幅は 16384、枚は 2048 まで。立方体にはならない @test(sake::guests d3d11lines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
fn linear(desc: [u32; 8]) -> Result<Resource, Refused> {
    let [width, asked, array, format, usage, bind, cpu, misc] = desc;
    if width >= LONGEST || array > MOST_SLICES || misc & MISC_CUBE != 0 {
        return Err(BAD);
    }
    let texels = Texels { size: [width, 1, 1], mips: asked, array, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Line, texels, TEXTURE_1D)?;
    Ok(Resource { desc: vec![width, made.mips, array, format, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は E_INVALIDARG、測っていない組は `Unmeasured`、大きさがあふれれば E_OUTOFMEMORY
/// - 後: 立方体は正方形で枚が 6 の倍数、標本の数は形が受けて質が 0 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (全ての語を確かめる)
pub(crate) fn plane(desc: [u32; 11]) -> Result<Resource, Refused> {
    let [width, height, asked, array, format, samples, grade, usage, bind, cpu, misc] = desc;
    if width > LONGEST || height > LONGEST {
        return Err(Refused::Unmeasured(D3d11Case::HugeTexture));
    }
    let cube = misc & MISC_CUBE != 0 && (width != height || !array.is_multiple_of(6));
    let sampled = samples.is_power_of_two() && samples <= 16 && quality(table(format), samples).is_ok_and(|levels| grade < levels);
    if cube || !sampled || array > MOST_SLICES {
        return Err(BAD);
    }
    let texels = Texels { size: [width, height, 1], mips: asked, array, format, samples, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Plane, texels, TEXTURE_2D)?;
    Ok(Resource { desc: vec![width, height, made.mips, array, format, samples, grade, usage, bind, cpu, misc], ..made })
=======
    Err(unsupported(api, case))
>>>>>>> origin/main
}

/// 画面へ出す鎖の裏の面 (2D のテクスチャ) の、中身が 0 の資源。
///
/// # 契約
/// - 拒む: 測っていない寸法か形は `Unmeasured`、大きさが尽きれば `TooBig`
/// - 後: 1 段・1 枚・標本 1 つの、描く先とシェーダの資源になる DEFAULT のテクスチャ @test(sake::guests d3d11swap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 寸法と番号はどの値でも ([`plane`] が確かめる)
pub(crate) fn back_buffer([width, height]: [u32; 2], format: u32) -> Result<Resource<Memory>, Refused> {
    let resource = plane([width, height, 1, 1, format, 1, 0, 0, BIND_SHADER | BIND_TARGET, 0, 0])?;
    let len = resource.allocation().and_then(|len| usize::try_from(len).ok());
    let len = len.ok_or(Refused::TooBig)?;
    Ok(resource.holding(Memory::Host(Contents::of(vec![0; len]))))
}

/// `resource` の中身を 0 で確保し、装置 `device` の子として作る。
///
/// # 契約
/// - 拒む: 確保の途中で止まれば `End`
/// - 後: 見せる参照 1 の資源の主な面。確保できなければ `Ok(None)` @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保した後で止まる
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
<<<<<<< next
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Resource) -> Result<Option<u32>, End>)]
pub(crate) fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, device: Id, mut resource: Resource) -> Result<Option<u32>, End> {
    let Some(len) = total(&resource).filter(|len| *len <= i32::MAX.unsigned_abs()) else {
=======
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, Id, Resource<()>) -> Result<Option<u32>, End>)]
fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, device: Id, resource: Resource<()>) -> Result<Option<u32>, End> {
    let Some(len) = resource.allocation() else {
>>>>>>> origin/main
        return Ok(None);
    };
    let memory = if matches!(resource.usage, Usage::Dynamic | Usage::Staging) {
        let Some(base) = needs::allocate_surface(ctx, len)? else {
            return Ok(None);
        };
        Memory::Guest(base)
    } else {
        let len = usize::try_from(len).map_err(|_| sake::win::state("資源の中身の長さ"))?;
        Memory::Host(Contents::of(vec![0; len]))
    };
    make(ctx, Kind::Child(Child::Resource(Box::new(resource.holding(memory)))), vec![device], Vec::new()).map(Some)
}

/// 初めの中身 (D3D11_SUBRESOURCE_DATA の並び) を読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 番ごとの、詰めた行の並び。番のどれかのデータが NULL なら `Ok(None)` @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, &Resource<()>, u32) -> Result<Option<Vec<Vec<u8>>>, End>)]
fn initial(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, resource: &Resource<()>, data: u32) -> Result<Option<Vec<Vec<u8>>>, End> {
    let bad = || unsupported(api, D3d11Case::BadPointer);
    let mut parts = Vec::new();
    for sub in 0..resource.subs() {
        let entry = sub.checked_mul(12).and_then(|at| data.checked_add(at)).ok_or_else(bad)?;
        let [memory, row, slice]: [u32; 3] = abi::read_value(ctx.process(), ctx.env(), Va::new(entry)).or_unsupported(api, D3d11Case::BadPointer)?;
        if memory == 0 {
            return Ok(None);
        }
        let part = resource.part(sub).ok_or_else(bad)?;
        parts.push(super::copy::gather(ctx, api, resource.unit, part.level.size, (memory, row, slice))?);
    }
    Ok(Some(parts))
}

/// 確かめた資源を作り、初めの中身を写し、`out` へ書く。
///
/// # 契約
/// - 拒む: 測っていない組、読み書きできない番地なら `End`
/// - 後: 誤った説明は E_INVALIDARG (出力先があれば NULL を書く)。出力先が NULL なら作らず S_FALSE。確保できなければ E_OUTOFMEMORY。他は装置の参照を一つ持つ参照 1 の資源で S_OK @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Result<Resource<()>, Refused>, (Va, Va)) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, this: u32, checked: Result<Resource<()>, Refused>, (data, out): (Va, Va)) -> Result<Reply, End> {
    let device = ctx.dll().device(api, this)?.0;
    let resource = match checked {
        Ok(resource) => resource,
        Err(refused) => return failed(ctx, api, out.get(), refused),
    };
    let contents = if data.get() == 0 { None } else { Some(initial(ctx, api, &resource, data.get())?) };
    if contents == Some(None) || (contents.is_none() && resource.usage == Usage::Immutable) || (contents.is_some() && resource.samples > 1) {
        return failed(ctx, api, out.get(), Refused::Bad);
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let Some(made) = settle(ctx, device, resource)? else {
        return failed(ctx, api, out.get(), Refused::TooBig);
    };
    let id = ctx.dll().id(api, made)?;
    for (sub, rows) in contents.flatten().unwrap_or_default().into_iter().enumerate() {
        let part = u32::try_from(sub).ok().and_then(|sub| ctx.dll().resource_of(id).ok()?.part(sub));
        let part = part.ok_or(unsupported(api, D3d11Case::BadPointer))?;
        super::copy::scatter(ctx, id, part, ([0; 3], part.level.size), &rows)?;
    }
    put(ctx, api, out.get(), &made.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// 作れなかった答え。
///
/// # 契約
/// - 拒む: 測っていない組、書けない出力先なら `End`
/// - 後: 出力先があれば NULL を書き、拒む答えを返す @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Refused) -> Result<Reply, End>)]
pub(super) fn failed(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, out: u32, refused: Refused) -> Result<Reply, End> {
    let code = code(api, refused)?;
    if out != 0 {
        put(ctx, api, out, &0u32.to_le_bytes())?;
    }
    Ok(Reply::Return(code))
}

/// ゲストの説明の語を読む。
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32) -> Result<Option<[u32; N]>, End>)]
pub(super) fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, desc: u32) -> Result<Option<[u32; N]>, End> {
    if desc == 0 {
        return Ok(None);
    }
    abi::read_value(ctx.process(), ctx.env(), Va::new(desc)).or_unsupported(api, D3d11Case::BadPointer).map(Some)
}

/// ID3D11Device::CreateBuffer。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のバッファで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_buffer(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateBuffer";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(buffer);
    finish(ctx, API, this.0, checked, (data, out))
}

/// ID3D11Device::CreateTexture1D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11lines::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture1d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture1D";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(linear);
    finish(ctx, API, this.0, checked, (data, out))
}

/// ID3D11Device::CreateTexture2D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形・寸法、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture2d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture2D";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(plane);
    finish(ctx, API, this.0, checked, (data, out))
}

/// ID3D11Device::CreateTexture3D。
///
/// # 契約
/// - 拒む: 装置でない、測っていない旗・形、読み書きできない番地なら `End`
/// - 後: 受ける説明なら参照 1 のテクスチャで S_OK、誤った説明か NULL の説明は E_INVALIDARG で NULL @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_texture3d(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, data, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateTexture3D";
    let checked = words(ctx, API, desc.get())?.ok_or(Refused::Bad).and_then(volume);
    finish(ctx, API, this.0, checked, (data, out))
}
