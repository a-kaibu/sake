//! d3d12.dll の関数の表と、根の署名の直列化と読み戻しの入口・読み手の方法。
//!
//! 規則は [`sake_d3d12_core::root`] にあり、ここはゲストのメモリを読み書きする。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, DataLength, Revision};
use crate::d3d12::cases::D3d12Case;
use sake::win::ctx::Ctx;
use sake_shader::dxbc::assemble;
use sake::win::ole32::com::S_OK;

use super::device::{enable_experimental_features, get_debug_interface, get_interface};
use super::object::{self, Described, E_NOINTERFACE, Kind, create, drop_one, hand, owner};
use super::opening::create_device;
use sake_d3d12_core::root::desc::{self, Head, PARAMETER_LEN, VERSION_LEN};
use sake_d3d12_core::root::rts0::{self, Unread};
use sake_d3d12_core::root::verify::{Warning, verify};
use sake_d3d12_core::root::{Asked, Body, Elements, Layout, Parameter, Root, Version};
use super::{D3d12, needs};
mod deserializer;
use deserializer::{create_root_signature_deserializer, create_versioned_root_signature_deserializer};
pub(super) use deserializer::{fresh, get_root_signature_desc, get_root_signature_desc_at_version, get_unconverted_root_signature_desc};
#[cfg(kani)]
pub(super) use deserializer::place;

/// 実装している d3d12 の関数。
pub static APIS: [Api; 8] = [
    api!(D3d12, "D3D12CreateDevice", create_device),
    api!(D3d12, "D3D12CreateRootSignatureDeserializer", create_root_signature_deserializer),
    api!(D3d12, "D3D12CreateVersionedRootSignatureDeserializer", create_versioned_root_signature_deserializer),
    api!(D3d12, "D3D12EnableExperimentalFeatures", enable_experimental_features),
    api!(D3d12, "D3D12GetDebugInterface", get_debug_interface),
    api!(D3d12, "D3D12GetInterface", get_interface),
    api!(D3d12, "D3D12SerializeRootSignature", serialize_root_signature),
    api!(D3d12, "D3D12SerializeVersionedRootSignature", serialize_versioned_root_signature),
];

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// 直列化の結果。
enum Serialized {
    /// 塊と、成功しても渡す知らせの文。
    Made(Vec<u8>, Option<&'static str>),
    /// 知らせの文のある失敗 (検査)。
    Refused(String),
    /// 知らせの文の無い失敗 (1.2 の形に直せない)。
    Unconverted,
}

/// 番地 `at` の `count` 個の `each` バイトの並び。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらないか読めなければ `End`
/// - 後: 並びのバイト。0 個なら番地に触れない @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, u32, u32, u32) -> Result<Vec<u8>, End>)]
fn array(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, at: u32, count: u32, each: u32) -> Result<Vec<u8>, End> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let len = Elements { count, each }.bytes().ok_or(unsupported(api, D3d12Case::UnreadableDescription))?;
    abi::read_vec(ctx.process(), ctx.env(), Va::new(at), sake::guest::host_len(len)).or_unsupported(api, D3d12Case::UnreadableDescription)
}

/// 番地 `at` の、版 `version` の D3D12_ROOT_SIGNATURE_DESC。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 1.2 の形に直した、検査の前の記述 @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, u32, Version) -> Result<Root<Asked>, End>)]
fn read_root(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, at: u32, version: Version) -> Result<Root<Asked>, End> {
    let [count, parameter_at, sampler_count, sampler_at, flags] = desc::words(&array(ctx, api, at, 1, PARAMETER_LEN)?);
    let mut parameters = Vec::new();
    for row in array(ctx, api, parameter_at, count, PARAMETER_LEN)?.chunks_exact(sake::guest::host_len(PARAMETER_LEN)) {
        let (visibility, head) = desc::head(desc::words(row), version);
        let body = match head {
            Head::Table { count, at } => Ok(Body::Table(desc::ranges(&array(ctx, api, at, count, version.range_len())?, version))),
            Head::Whole(body) => body,
        };
        parameters.push(Parameter { visibility, body });
    }
    let samplers = desc::samplers(&array(ctx, api, sampler_at, sampler_count, version.sampler_len())?, version);
    Ok(Root { parameters, samplers, flags })
}

/// 記述 `root` を版 `version` の塊にする。
///
/// # 契約
/// - 拒む: 塊の大きさが 32 ビットに収まらなければ `Limit`
/// - 後: 1.1 までの版は、知らない種類のパラメーターがあれば検査の前に知らせの文無しで失敗する。検査の失敗は知らせの文 @test(sake::guests d3d12root::the_default_host_matches_windows)
fn serialized(root: Root<Asked>, version: Version) -> Result<Serialized, End> {
    if !version.sampler_flagged() && root.parameters.iter().any(|parameter| parameter.body.is_err()) {
        return Ok(Serialized::Unconverted);
    }
    let verified = match verify(root) {
        Ok(verified) => verified,
        Err(fault) => return Ok(Serialized::Refused(fault.text())),
    };
    let part = rts0::encode(&verified, version).ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let container = assemble(&[(rts0::TAG, &part)]).ok_or(End::Limit(kome::Resource::BackingBytes))?;
    Ok(Serialized::Made(container, verified.warning().map(Warning::text)))
}

/// 知らせの文 `text` (無ければ NULL) を `out` (NULL なら書かない) へ書く。
///
/// # 契約
/// - 拒む: 作れなければ `Limit`。出力先に書けなければ access violation
/// - 後: 終わりの 0 まで含む ID3DBlob か NULL を書いた @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, Option<&str>) -> Result<Result<(), Reply>, End>)]
fn put_text(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, text: Option<&str>) -> Result<Result<(), Reply>, End> {
    if out.get() == 0 {
        return Ok(Ok(()));
    }
    let Some(text) = text else { return ctx.write_or_raise(out, &[0; 4]) };
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    needs::put_blob(ctx, out, &bytes)
}

/// 直列化の結果 `made` を出力先へ書いた答え。`clears` なら失敗のとき塊の出力先に NULL を書く。
///
/// # 契約
/// - 前: `out` は NULL でない @caller
/// - 拒む: 作れなければ `Limit`。出力先に書けなければ access violation
/// - 後: 成功は塊と知らせの文か NULL で S_OK。失敗は知らせの文か NULL で E_INVALIDARG @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Serialized, bool, Va, Va) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, D3d12>, made: Serialized, clears: bool, out: Va, errors: Va) -> Result<Reply, End> {
    let (result, wrote, said) = match made {
        Serialized::Made(container, warning) => (S_OK, needs::put_blob(ctx, out, &container)?, warning.map(String::from)),
        Serialized::Refused(text) => (E_INVALIDARG, cleared(ctx, clears, out)?, Some(text)),
        Serialized::Unconverted => (E_INVALIDARG, cleared(ctx, clears, out)?, None),
    };
    if let Err(reply) = wrote {
        return Ok(reply);
    }
    Ok(match put_text(ctx, errors, said.as_deref())? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// `clears` なら `out` に NULL を書く。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: `clears` なら NULL を書いた。でなければ触れない @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, bool, Va) -> Result<Result<(), Reply>, End>)]
fn cleared(ctx: &mut Ctx<'_, '_, D3d12>, clears: bool, out: Va) -> Result<Result<(), Reply>, End> {
    if clears { ctx.write_or_raise(out, &[0; 4]) } else { Ok(Ok(())) }
}

/// D3D12SerializeRootSignature — 版 1.0 の記述を塊にする。
///
/// # 契約
/// - 拒む: 読めない記述なら `End`。出力先に書けなければ access violation
/// - 後: 記述か塊の出力先が NULL なら何にも触れず E_INVALIDARG。版が 1 でなければ、塊の出力先に触れず知らせの文と E_INVALIDARG。検査の失敗は塊の出力先に触れない。成功は塊と、知らせの文か NULL。最後のエラーは変えない @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, Revision, Va, Va)) -> Result<Reply, End>)]
fn serialize_root_signature(ctx: &mut Ctx<'_, '_, D3d12>, (desc, number, out, errors): (Va, Revision, Va, Va)) -> Result<Reply, End> {
    if desc.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let made = if number.0 == Version::V10.number() {
        let root = read_root(ctx, "D3D12SerializeRootSignature", desc.get(), Version::V10)?;
        serialized(root, Version::V10)?
    } else {
        Serialized::Refused(format!("D3DSerializeRootSignature: unsupported root signature version ({})\n", number.0))
    };
    answer(ctx, made, false, out, errors)
}

/// D3D12SerializeVersionedRootSignature — 版の付いた記述を、その版の塊にする。
///
/// # 契約
/// - 拒む: 読めない記述なら `End`。出力先に書けなければ access violation
/// - 後: 記述か塊の出力先が NULL なら何にも触れず E_INVALIDARG。知らない版は両方の出力先に NULL を書いて E_INVALIDARG。検査の失敗は塊の出力先に NULL を書く。成功は塊と、知らせの文か NULL。最後のエラーは変えない @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, Va, Va)) -> Result<Reply, End>)]
fn serialize_versioned_root_signature(ctx: &mut Ctx<'_, '_, D3d12>, (desc, out, errors): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D3D12SerializeVersionedRootSignature";
    if desc.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let [number] = desc::words(&array(ctx, API, desc.get(), 1, VERSION_LEN)?);
    let made = match Version::of(number) {
        Some(version) => {
            let root = read_root(ctx, API, desc.wrapping_add(VERSION_LEN).get(), version)?;
            serialized(root, version)?
        }
        None => Serialized::Unconverted,
    };
    answer(ctx, made, true, out, errors)
}

/// 読んだ記述 `root` (塊の版は `own`) の三つの版を、ヒープの一つのブロックに置く。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらないかブロックを取れなければ `Limit`。書けなければ `End`
/// - 後: 三つの版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, Version, &Root<Body>) -> Result<Described, End>)]
fn describe(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, own: Version, root: &Root<Body>) -> Result<Described, End> {
    const FULL: End = End::Limit(kome::Resource::BackingBytes);
    let mut sizes = [0usize; 3];
    for (size, version) in sizes.iter_mut().zip(Version::ALL) {
        *size = desc::laid(root, version, 0).ok_or(FULL)?.len();
    }
    let layout = Layout::of(sizes).ok_or(FULL)?;
    let block = needs::heap_alloc(ctx, layout.len)?;
    let at = layout.placed(block).ok_or(FULL)?;
    for (place, version) in at.into_iter().zip(Version::ALL) {
        let bytes = desc::laid(root, version, place).ok_or(FULL)?;
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(place), &bytes).or_unsupported(api, D3d12Case::UnreadableDescription)?;
    }
    Ok(Described { own, block, at })
}
