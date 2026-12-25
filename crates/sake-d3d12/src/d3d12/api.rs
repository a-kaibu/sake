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
use sake_d3d12_core::root::{Asked, Body, Parameter, Root, Version};
use super::{D3d12, needs};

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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と数はどの値でも (読めるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, u32, u32, u32) -> Result<Vec<u8>, End>)]
fn array(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, at: u32, count: u32, each: u32) -> Result<Vec<u8>, End> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let len = count.checked_mul(each).ok_or(unsupported(api, D3d12Case::UnreadableDescription))?;
    abi::read_vec(ctx.process(), ctx.env(), Va::new(at), sake::guest::host_len(len)).or_unsupported(api, D3d12Case::UnreadableDescription)
}

/// 番地 `at` の、版 `version` の D3D12_ROOT_SIGNATURE_DESC。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 1.2 の形に直した、検査の前の記述 @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めるかを確かめる)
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
///
/// 篩型で絞らない: 記述はどれでも (検査する)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, bool, Va) -> Result<Result<(), Reply>, End>)]
fn cleared(ctx: &mut Ctx<'_, '_, D3d12>, clears: bool, out: Va) -> Result<Result<(), Reply>, End> {
    if clears { ctx.write_or_raise(out, &[0; 4]) } else { Ok(Ok(())) }
}

/// D3D12SerializeRootSignature — 版 1.0 の記述を塊にする。
///
/// # 契約
/// - 拒む: 読めない記述なら `End`。出力先に書けなければ access violation
/// - 後: 記述か塊の出力先が NULL なら何にも触れず E_INVALIDARG。版が 1 でなければ、塊の出力先に触れず知らせの文と E_INVALIDARG。検査の失敗は塊の出力先に触れない。成功は塊と、知らせの文か NULL。最後のエラーは変えない @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 記述はどれでも
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, Version, &Root<Body>) -> Result<Described, End>)]
fn describe(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, own: Version, root: &Root<Body>) -> Result<Described, End> {
    const FULL: End = End::Limit(kome::Resource::BackingBytes);
    let mut offsets = [0u32; 3];
    let mut len = 0u32;
    for (offset, version) in offsets.iter_mut().zip(Version::ALL) {
        *offset = len;
        let size = desc::laid(root, version, 0).and_then(|bytes| u32::try_from(bytes.len()).ok()).ok_or(FULL)?;
        len = len.checked_add(size).ok_or(FULL)?;
    }
    let block = needs::heap_alloc(ctx, len)?;
    let mut at = [0u32; 3];
    for ((place, offset), version) in at.iter_mut().zip(offsets).zip(Version::ALL) {
        *place = block.checked_add(offset).ok_or(FULL)?;
        let bytes = desc::laid(root, version, *place).ok_or(FULL)?;
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(*place), &bytes).or_unsupported(api, D3d12Case::UnreadableDescription)?;
    }
    Ok(Described { own, block, at })
}

/// 塊 `data` を読む `kind` の読み手を作り、`iid` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 読めない塊、[`D3d12Case::ParametersOutside`] の塊なら `End`。出力先に書けなければ access violation
/// - 後: NULL の出力先は E_INVALIDARG。読めない並びの塊は NULL と E_INVALIDARG。答えない IID は NULL と E_NOINTERFACE。成功は参照 1 の読み手 @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, Kind, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn read_back(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, kind: Kind, (data, size, iid, out): (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let container = if data.get() == 0 {
        Vec::new()
    } else {
        abi::read_vec(ctx.process(), ctx.env(), data, sake::guest::host_len(size.0)).or_unsupported(api, D3d12Case::UnreadableContainer)?
    };
    let refused = match rts0::decode(&container, data.get()) {
        Ok((own, root)) => match ctx.read_or_raise::<[u8; 16]>(iid)? {
            Ok(wanted) if kind.answering(&wanted).is_some() => {
                let described = describe(ctx, api, own, &root)?;
                return fresh(ctx, kind, Some(described), &wanted, out);
            }
            Ok(_) => E_NOINTERFACE,
            Err(reply) => return Ok(reply),
        },
        Err(Unread::Refused) => E_INVALIDARG,
        Err(Unread::Outside) => return Err(unsupported(api, D3d12Case::ParametersOutside)),
    };
    Ok(match ctx.write_or_raise(out, &[0; 4])? {
        Ok(()) => Reply::Return(refused),
        Err(reply) => reply,
    })
}

/// `kind` の新しいオブジェクトの `iid` のポインタを `out` へ書いた答え。
///
/// # 契約
/// - 拒む: 作れなければ `End`。出力先に書けなければ access violation
/// - 後: 答える IID なら参照 1 のオブジェクトと S_OK。答えなければ残さず [`object::hand`] の失敗 @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Kind, Option<Described>, &[u8; 16], Va) -> Result<Reply, End>)]
pub(super) fn fresh(ctx: &mut Ctx<'_, '_, D3d12>, kind: Kind, described: Option<Described>, iid: &[u8; 16], out: Va) -> Result<Reply, End> {
    let first = create(ctx, kind, described)?;
    let (_, object) = owner(ctx, "D3D12GetInterface", first)?;
    let reply = hand(ctx, first, &object, iid, out)?;
    drop_one(ctx, first)?;
    Ok(reply)
}

/// D3D12CreateRootSignatureDeserializer — 塊の版 1.0 の記述を返す読み手を作る。
///
/// # 契約
/// - 拒む: [`read_back`] の扱わない塊なら `End`。出力先に書けなければ access violation
/// - 後: ID3D12RootSignatureDeserializer だけを答える [`read_back`]。最後のエラーは変えない @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn create_root_signature_deserializer(ctx: &mut Ctx<'_, '_, D3d12>, args: (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    read_back(ctx, "D3D12CreateRootSignatureDeserializer", Kind::Reader, args)
}

/// D3D12CreateVersionedRootSignatureDeserializer — 塊の記述をどの版でも返す読み手を作る。
///
/// # 契約
/// - 拒む: [`read_back`] の扱わない塊なら `End`。出力先に書けなければ access violation
/// - 後: ID3D12VersionedRootSignatureDeserializer だけを答える [`read_back`]。最後のエラーは変えない @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn create_versioned_root_signature_deserializer(ctx: &mut Ctx<'_, '_, D3d12>, args: (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    read_back(ctx, "D3D12CreateVersionedRootSignatureDeserializer", Kind::VersionedReader, args)
}

/// 読み手 `this` の持つ記述。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`
/// - 後: 記述の番地 @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn described(ctx: &Ctx<'_, '_, D3d12>, api: &'static str, this: u32) -> Result<Described, End> {
    let (_, object) = object::owner(ctx, api, this)?;
    object.described.ok_or(unsupported(api, D3d12Case::NotDirect3dObject))
}

/// 記述 `described` の版 `version` の番地。
///
/// # 契約
/// - 後: その版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 @test(sake::guests d3d12back::the_default_host_matches_windows) @kani(d3d12_places_follow_the_version)
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
pub(super) const fn place(described: &Described, version: Version) -> u32 {
    let [first, second, third] = described.at;
    match version {
        Version::V10 => first,
        Version::V11 => second,
        Version::V12 => third,
    }
}

/// ID3D12RootSignatureDeserializer::GetRootSignatureDesc。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`
/// - 後: 版 1.0 に直した D3D12_ROOT_SIGNATURE_DESC の番地 (呼ぶ度に同じ) @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_root_signature_desc(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let described = described(ctx, "ID3D12RootSignatureDeserializer::GetRootSignatureDesc", this.0)?;
    Ok(Reply::Return(place(&described, Version::V10).wrapping_add(VERSION_LEN)))
}

/// ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 頼まれた版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 (呼ぶ度に同じ) と S_OK。知らない版は出力先に触れず E_FAIL @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, Revision, Va)) -> Result<Reply, End>)]
pub(super) fn get_root_signature_desc_at_version(ctx: &mut Ctx<'_, '_, D3d12>, (this, number, out): (ComObject, Revision, Va)) -> Result<Reply, End> {
    let described = described(ctx, "ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion", this.0)?;
    let Some(version) = Version::of(number.0) else { return Ok(Reply::Return(E_FAIL)) };
    Ok(match ctx.write_or_raise(out, &place(&described, version).to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`
/// - 後: 塊の版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 @test(sake::guests d3d12back::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_unconverted_root_signature_desc(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let described = described(ctx, "ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc", this.0)?;
    Ok(Reply::Return(place(&described, described.own)))
}
