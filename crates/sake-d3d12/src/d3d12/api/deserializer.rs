//! 根の署名を読み戻す物と、その方法。
use super::*;

/// 塊 `data` を読む `kind` の読み手を作り、`iid` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: 読めない塊、[`D3d12Case::ParametersOutside`] の塊なら `End`。出力先に書けなければ access violation
/// - 後: NULL の出力先は E_INVALIDARG。読めない並びの塊は NULL と E_INVALIDARG。答えない IID は NULL と E_NOINTERFACE。成功は参照 1 の読み手 @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, &str, Kind, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn read_back(ctx: &mut Ctx<'_, '_, D3d12>, api: &'static str, kind: Kind, (data, size, iid, out): (Va, DataLength, Va, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Kind, Option<Described>, &[u8; 16], Va) -> Result<Reply, End>)]
pub(in crate::d3d12) fn fresh(ctx: &mut Ctx<'_, '_, D3d12>, kind: Kind, described: Option<Described>, iid: &[u8; 16], out: Va) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_root_signature_deserializer(ctx: &mut Ctx<'_, '_, D3d12>, args: (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    read_back(ctx, "D3D12CreateRootSignatureDeserializer", Kind::Reader, args)
}

/// D3D12CreateVersionedRootSignatureDeserializer — 塊の記述をどの版でも返す読み手を作る。
///
/// # 契約
/// - 拒む: [`read_back`] の扱わない塊なら `End`。出力先に書けなければ access violation
/// - 後: ID3D12VersionedRootSignatureDeserializer だけを答える [`read_back`]。最後のエラーは変えない @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_versioned_root_signature_deserializer(ctx: &mut Ctx<'_, '_, D3d12>, args: (Va, DataLength, Va, Va)) -> Result<Reply, End> {
    read_back(ctx, "D3D12CreateVersionedRootSignatureDeserializer", Kind::VersionedReader, args)
}

/// 読み手 `this` の持つ記述。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`
/// - 後: 記述の番地 @test(sake::guests d3d12back::the_default_host_matches_windows)
pub(super) fn described(ctx: &Ctx<'_, '_, D3d12>, api: &'static str, this: u32) -> Result<Described, End> {
    let (_, object) = object::owner(ctx, api, this)?;
    object.described.ok_or(unsupported(api, D3d12Case::NotDirect3dObject))
}

/// 記述 `described` の版 `version` の番地。
///
/// # 契約
/// - 後: その版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 @test(sake::guests d3d12back::the_default_host_matches_windows) @kani(d3d12_places_follow_the_version)
pub(in crate::d3d12) const fn place(described: &Described, version: Version) -> u32 {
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
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn get_root_signature_desc(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let described = described(ctx, "ID3D12RootSignatureDeserializer::GetRootSignatureDesc", this.0)?;
    Ok(Reply::Return(place(&described, Version::V10).wrapping_add(VERSION_LEN)))
}

/// ID3D12VersionedRootSignatureDeserializer::GetRootSignatureDescAtVersion。
///
/// # 契約
/// - 拒む: 読み手でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 頼まれた版の D3D12_VERSIONED_ROOT_SIGNATURE_DESC の番地 (呼ぶ度に同じ) と S_OK。知らない版は出力先に触れず E_FAIL @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, Revision, Va)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn get_root_signature_desc_at_version(ctx: &mut Ctx<'_, '_, D3d12>, (this, number, out): (ComObject, Revision, Va)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn get_unconverted_root_signature_desc(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let described = described(ctx, "ID3D12VersionedRootSignatureDeserializer::GetUnconvertedRootSignatureDesc", this.0)?;
    Ok(Reply::Return(place(&described, described.own)))
}
