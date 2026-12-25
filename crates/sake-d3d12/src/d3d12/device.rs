//! 装置の方法と、検査の層などを返す入口。装置の作成は [`super::opening`]。
//!
//! 描く仕事はここには無い (GPU の仕事はホストの WebGPU が受け持つ)。
//! 答えは GPU の無い Windows の WARP のもの (guest/d3d12dev.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::state;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, ValueType};
use crate::d3d12::cases::D3d12Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{S_OK, guid};

use super::D3d12;
use super::api::fresh;
use super::object::{E_NOINTERFACE, Kind, Object, owner};
use super::opening::DXGI_ERROR_DEVICE_RESET;

/// S_FALSE。
const S_FALSE: u32 = 1;
/// 実験の機能のうち、WARP で入れられるただ一つのもの (D3D12TiledResourceTier4)。
const TILED_RESOURCE_TIER_4: [u8; 16] = guid(0xC9C4_725F, 0xA81A, 0x4F56, [0x8C, 0x5B, 0xC5, 0x10, 0x39, 0xD6, 0x94, 0xFB]);

/// D3D12GetInterface のクラスと、作るオブジェクト。
static CLASSES: [([u8; 16], Kind); 5] = [
    (guid(0xF235_2AEB, 0xDD84, 0x49FE, [0xB9, 0x7B, 0xA9, 0xDC, 0xFD, 0xCC, 0x1B, 0x4F]), Kind::Debug),
    (guid(0xE382_16B1, 0x3C8C, 0x4833, [0xAA, 0x09, 0x0A, 0x06, 0xB6, 0x5D, 0x96, 0xC8]), Kind::Tools),
    (guid(0x4A75_BBC4, 0x9FF4, 0x4AD8, [0x9F, 0x18, 0xAB, 0xAE, 0x84, 0xDC, 0x5F, 0xF2]), Kind::Removed),
    (guid(0x7CDA_6ACA, 0xA03E, 0x49C8, [0x94, 0x58, 0x03, 0x34, 0xD2, 0x0E, 0x07, 0xCE]), Kind::Sdk),
    (guid(0x1148_63BF, 0xC386, 0x4AEE, [0xB3, 0x9D, 0x8F, 0x0B, 0xBB, 0x06, 0x29, 0x55]), Kind::Factory),
];

/// 頼まれた IID `iid` を読む。出力先 `out` が NULL なら IID を見ずに S_FALSE の答え。
///
/// # 契約
/// - 拒む: IID を読めなければ access violation
/// - 後: IID の 16 バイトか、NULL の出力先の S_FALSE @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, Va) -> Result<Result<[u8; 16], Reply>, End>)]
pub(super) fn wanted(ctx: &mut Ctx<'_, '_, D3d12>, iid: Va, out: Va) -> Result<Result<[u8; 16], Reply>, End> {
    if out.get() == 0 {
        return Ok(Err(Reply::Return(S_FALSE)));
    }
    ctx.read_or_raise(iid)
}

/// クラス `class` が作るオブジェクトの種類。
///
/// # 契約
/// - 拒む: 知らないクラスなら `None`
/// - 後: 五つのクラスの一つの種類 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_classes_make_their_kinds)
///
/// 篩型で絞らない: クラスはどの値でも (表を引くだけ)
pub(super) fn class_kind(class: &[u8; 16]) -> Option<Kind> {
    for (id, kind) in &CLASSES {
        if id == class {
            return Some(*kind);
        }
    }
    None
}

/// D3D12GetInterface — `class` のオブジェクトを作る。
///
/// # 契約
/// - 拒む: クラスか IID を読めないか出力先に書けなければ access violation
/// - 後: 知らないクラスは出力先に触れず E_NOINTERFACE。NULL の出力先は IID を見ずに S_FALSE。他は呼ぶ度に新しいオブジェクト。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_interface(ctx: &mut Ctx<'_, '_, D3d12>, (class, iid, out): (Va, Va, Va)) -> Result<Reply, End> {
    let class = match ctx.read_or_raise::<[u8; 16]>(class)? {
        Ok(class) => class,
        Err(reply) => return Ok(reply),
    };
    let Some(kind) = class_kind(&class) else { return Ok(Reply::Return(E_NOINTERFACE)) };
    match wanted(ctx, iid, out)? {
        Ok(wanted) => fresh(ctx, kind, None, &wanted, out),
        Err(reply) => Ok(reply),
    }
}

/// D3D12GetDebugInterface が `wanted` のために作るオブジェクトの種類。
///
/// # 契約
/// - 後: 検査の層・道具・外れたときの記録の設定の順で、`wanted` を答える始めの種類。どれも答えなければ検査の層 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_debug_kinds_answer)
///
/// 篩型で絞らない: IID はどの値でも (表を引くだけ)
pub(super) fn debug_kind(wanted: &[u8; 16]) -> Kind {
    for kind in [Kind::Debug, Kind::Tools, Kind::Removed] {
        if kind.answering(wanted).is_some() {
            return kind;
        }
    }
    Kind::Debug
}

/// D3D12GetDebugInterface — 検査の層・道具・外れたときの記録の設定のどれかを作る。
///
/// # 契約
/// - 拒む: IID を読めないか出力先に書けなければ access violation
/// - 後: NULL の出力先は IID を見ずに S_FALSE。IID を答える始めの種類 (IUnknown は検査の層) の新しいオブジェクト。無ければ NULL と E_NOINTERFACE。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_debug_interface(ctx: &mut Ctx<'_, '_, D3d12>, (iid, out): (Va, Va)) -> Result<Reply, End> {
    let wanted = match wanted(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    fresh(ctx, debug_kind(&wanted), None, &wanted, out)
}

/// 実験の機能 `feature` を WARP で入れられるか。
///
/// # 契約
/// - 後: D3D12TiledResourceTier4 だけ真 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_one_feature_is_enableable)
///
/// 篩型で絞らない: IID はどの値でも (比べるだけ)
pub(super) fn enableable(feature: &[u8; 16]) -> bool {
    *feature == TILED_RESOURCE_TIER_4
}

/// D3D12EnableExperimentalFeatures — 実験の機能を、頼まれた列のものだけにする。
///
/// # 契約
/// - 拒む: IID を読めなければ access violation
/// - 後: 無い列か、WARP で入れられる機能だけの列なら S_OK で、入れてある機能が変われば生きている装置は全て外れる ([`D3d12::switch`])。他を含めば何も変えず E_NOINTERFACE。設定の値と大きさには触れない。最後のエラーは変えない @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を外す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (DataLength, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn enable_experimental_features(ctx: &mut Ctx<'_, '_, D3d12>, (count, iids, _configurations, _sizes): (DataLength, Va, Va, Va)) -> Result<Reply, End> {
    let mut at = iids;
    for _ in 0..count.0 {
        match ctx.read_or_raise::<[u8; 16]>(at)? {
            Ok(feature) if enableable(&feature) => at = at.wrapping_add(16),
            Ok(_) => return Ok(Reply::Return(E_NOINTERFACE)),
            Err(reply) => return Ok(reply),
        }
    }
    ctx.dll_mut().switch(count.0 != 0)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D12Device::GetNodeCount。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 1 @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_node_count(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    on_device(ctx, "ID3D12Device::GetNodeCount", this.0)?;
    Ok(Reply::Return(1))
}

/// ID3D12Device::GetDescriptorHandleIncrementSize。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`increment`] @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, ValueType)) -> Result<Reply, End>)]
pub(super) fn get_descriptor_handle_increment_size(ctx: &mut Ctx<'_, '_, D3d12>, (this, kind): (ComObject, ValueType)) -> Result<Reply, End> {
    on_device(ctx, "ID3D12Device::GetDescriptorHandleIncrementSize", this.0)?;
    Ok(Reply::Return(increment(kind.0)))
}

/// 種類 `kind` (D3D12_DESCRIPTOR_HEAP_TYPE) の記述子の間隔。
///
/// # 契約
/// - 後: 資源とサンプラーは 64、描画先は 16、奥行きは 4、知らない種類は 0 @test(sake::guests d3d12dev::the_default_host_matches_windows) @kani(d3d12_increments_are_the_four)
///
/// 篩型で絞らない: ゲストの渡す番号はどの値でも
pub(super) const fn increment(kind: u32) -> u32 {
    match kind {
        0 | 1 => 64,
        2 => 16,
        3 => 4,
        _ => 0,
    }
}

/// ID3D12Device::GetDeviceRemovedReason。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 実験の機能の切り替えで外れていれば DXGI_ERROR_DEVICE_RESET、他は S_OK @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_device_removed_reason(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (_, device) = on_device(ctx, "ID3D12Device::GetDeviceRemovedReason", this.0)?;
    Ok(Reply::Return(if device.removed { DXGI_ERROR_DEVICE_RESET } else { S_OK }))
}

/// ID3D12Device::GetAdapterLuid — 構造体を返す方法なので、呼び手が置き場所 `out` を渡す。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。置き場所に書けなければ access violation
/// - 後: 装置を作ったアダプターの LUID を書き、置き場所の番地を返す @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_adapter_luid(ctx: &mut Ctx<'_, '_, D3d12>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let (first, _) = on_device(ctx, "ID3D12Device::GetAdapterLuid", this.0)?;
    let adapter = ctx.dll().adapter_of(first).ok_or(state("装置のアダプターを覚えていない"))?;
    Ok(match ctx.write_or_raise(out, &adapter.luid().bytes())? {
        Ok(()) => Reply::Return(out.get()),
        Err(reply) => reply,
    })
}

/// `this` が装置のポインタか確かめる。
///
/// # 契約
/// - 拒む: 生きている装置のポインタでなければ `End`
/// - 後: 装置の始めのポインタと中身 @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn on_device(ctx: &Ctx<'_, '_, D3d12>, api: &'static str, this: u32) -> Result<(u32, Object), End> {
    let (first, object) = owner(ctx, api, this)?;
    if object.kind.is_device() { Ok((first, object)) } else { Err(unsupported(api, D3d12Case::NotDirect3dObject)) }
}
