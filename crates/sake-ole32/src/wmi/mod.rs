//! WMI: 場所を探す物 (IWbemLocator)・名前の空間への接続 (IWbemServices)・クラスのインスタンスの列挙 (IEnumWbemClassObject)・
//! インスタンス (IWbemClassObject)。答える機械の姿は [`machine`]。
//!
//! 全て Windows 実機 (guest/wmi.golden) で測った。
//! - 接続と列挙は WMI のサービスの代理で、参照の数え方と主な面の答えは他と同じだが、IUnknown は別のポインタになる。
//! - 場所を探す物を作るごと、つなぐごと、列挙するごとに新しいオブジェクトになる。
//! - 列挙の Next は、プロセスで最初に渡したインスタンスのときだけ最後のエラーを ERROR_SXS_KEY_NOT_FOUND にする (二つ目からは
//!   変えない)。終わりは WBEM_S_FALSE で、渡した数に 0 を書き、インスタンスの出力先には書かない。

mod machine;
#[cfg(kani)]
mod proofs;
pub mod vtables;

use sake::win::args::ComObject;
use sake::win::ole32::wmi::Thing;
use sake::end::End;
use sake::guest::Va;
use sake::text::Wide;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::cases::Ole32Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, com_out, guid};

mod query;
pub(crate) use query::{is_connection};
use query::{connect_server, create_instance_enum, get, next};

/// WBEM_S_FALSE (列挙の終わり)。
const WBEM_S_FALSE: u32 = 1;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// WBEM_INFINITE (Next が待つ時間)。
const FOREVER: u32 = u32::MAX;
/// WBEM_FLAG_RETURN_IMMEDIATELY と WBEM_FLAG_FORWARD_ONLY。
const FORWARD: u32 = 0x30;
/// 名前を読む上限 (UTF-16 の単位)。
const NAME_LIMIT: usize = 256;

/// IID_IWbemLocator。
const IID_LOCATOR: [u8; 16] = guid(0xDC12A687_737F_11CF_884D_00AA004B2E24);
/// IID_IWbemServices。
const IID_SERVICES: [u8; 16] = guid(0x9556DC99_828C_11CF_A37E_00AA003240C7);
/// IID_IEnumWbemClassObject。
const IID_ROWS: [u8; 16] = guid(0x027947E1_D731_11CE_A357_000000000001);
/// IID_IWbemClassObject。
const IID_ROW: [u8; 16] = guid(0xDC12A681_737F_11CF_884D_00AA004B2E24);

/// 尋ねた IID へのオブジェクトの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// 自分のポインタ。
    Itself,
    /// 答えない。
    Refused,
    /// 測っていない IID か、代理の IUnknown (別のポインタ)。
    Unmeasured,
}

/// 主なインターフェイスの IID。
///
/// # 契約
/// - 後: 種類の IID @kani(ole32_wmi_faces)
const fn own(thing: Thing) -> [u8; 16] {
    match thing {
        Thing::Locator => IID_LOCATOR,
        Thing::Services => IID_SERVICES,
        Thing::Rows { .. } => IID_ROWS,
        Thing::Row(_) => IID_ROW,
    }
}

/// 仮想関数の表。
///
/// # 契約
/// - 後: 種類の表 @test(sake::guests wmi::the_default_host_matches_windows)
const fn interface(thing: Thing) -> &'static Interface {
    match thing {
        Thing::Locator => &vtables::IWBEMLOCATOR,
        Thing::Services => &vtables::IWBEMSERVICES,
        Thing::Rows { .. } => &vtables::IENUMWBEMCLASSOBJECT,
        Thing::Row(_) => &vtables::IWBEMCLASSOBJECT,
    }
}

/// `iid` への答え。
///
/// # 契約
/// - 拒む: WMI の四つと IUnknown の他の IID、代理 (接続と列挙) の IUnknown は `Unmeasured`
/// - 後: 自分の IID と、代理でない物の IUnknown は `Itself`。WMI の他の三つは `Refused` @test(sake::guests wmi::the_default_host_matches_windows) @kani(ole32_wmi_faces)
fn face(thing: Thing, iid: [u8; 16]) -> Face {
    if iid == own(thing) {
        return Face::Itself;
    }
    match (thing, iid) {
        (Thing::Locator | Thing::Row(_), IID_IUNKNOWN) => Face::Itself,
        (_, IID_LOCATOR | IID_SERVICES | IID_ROWS | IID_ROW) => Face::Refused,
        _ => Face::Unmeasured,
    }
}

/// `this` の WMI のオブジェクト。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `api` の `End`
/// - 後: その種類と状態 @test(sake::guests wmi::the_default_host_matches_windows)
fn thing(ctx: &Ctx<'_, '_, Ole32>, api: &'static str, this: u32) -> Result<Thing, End> {
    ctx.dll().wmi.things.counted_value(this).ok_or(unsupported(api, Ole32Case::WmiNotObject))
}

/// 参照 1 の新しいオブジェクト。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画のポインタ @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Thing) -> Result<u32, End>)]
fn make(ctx: &mut Ctx<'_, '_, Ole32>, thing: Thing) -> Result<u32, End> {
    let addr = ctx.com_object(interface(thing))?;
    ctx.dll_mut().wmi.things.counted_insert(addr, thing);
    Ok(addr)
}

/// 場所を探す物を作り、`iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID、区画を作れなければ `End`
/// - 後: 答えない IID なら `None` (物は残らない)。他は参照 1 の新しい物 @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(crate) fn activate(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    match face(Thing::Locator, iid) {
        Face::Itself => make(ctx, Thing::Locator).map(Some),
        Face::Refused => Ok(None),
        Face::Unmeasured => Err(unsupported(api, Ole32Case::WmiInterface)),
    }
}

/// 引数の名前 `text` を読む。
///
/// # 契約
/// - 拒む: NULL、読めないか 256 単位より長い文字列なら `api` の `End`
/// - 後: 終わりの 0 の前までの文字列 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Wide, End>)]
fn name(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, text: u32) -> Result<Wide, End> {
    match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), NAME_LIMIT).or_fault()? {
        Ok(Some(text)) => Ok(text),
        Ok(None) | Err(_) => Err(unsupported(api, Ole32Case::UnreadableText)),
    }
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタ、読めない IID、測っていない IID ([`Thing::face`])、書けない出力先なら `End`
/// - 後: 答える IID なら自分のポインタを書いて参照を増やし S_OK。答えなければ NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Ole32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWbemLocator::QueryInterface";
    let thing = thing(ctx, API, this.0)?;
    let wanted = super::activate::read_guid(ctx, API, iid.get())?;
    let (found, answer) = match face(thing, wanted) {
        Face::Itself => {
            ctx.dll_mut().wmi.things.counted_add(this.0)?;
            (this.0, S_OK)
        }
        Face::Refused => (0, E_NOINTERFACE),
        Face::Unmeasured => return Err(unsupported(API, Ole32Case::WmiInterface)),
    };
    com_out(ctx.process(), ctx.env(), API, out.get(), &found.to_le_bytes())?;
    Ok(Reply::Return(answer))
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    thing(ctx, "IWbemLocator::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().wmi.things.counted_add(this.0)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: WMI のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らして残りの数。0 になれば区画を空ける。最後のエラーは変えない @test(sake::guests wmi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    thing(ctx, "IWbemLocator::Release", this.0)?;
    let (refs, removed) = ctx.dll_mut().wmi.things.counted_release(this.0)?;
    if removed.is_some() {
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(refs))
}
