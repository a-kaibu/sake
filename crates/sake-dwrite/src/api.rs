//! dwrite の関数の表 (`DWriteCreateFactory`) と、全てのオブジェクトが共にする IUnknown の方法、オブジェクトを作る手順。
//!
//! どの作る方法も、出力先へまず NULL を書いてから引数を確かめる (Windows 実機 guest/dwfactory.golden・dwparams.golden の null out は、
//! 引数が誤っていても access violation)。

use super::first::Work;
use super::ids::{face_of, factory_face};
use super::grips::guests_released;
use sake_dwrite_core::layout::grips::{Grip, released_grips};
use super::held::{dropped, kind_at, referenced};
use super::object::{Face, Factory, Kind, interface};
use super::Dwrite;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::portable::WordOut;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::{CreateFactory, Factories, Wanted};
use sake_save::Save;
use core::fmt::Debug;

/// 実装している dwrite の関数。
pub static APIS: [Api; 1] = [
    api!(Dwrite, "DWriteCreateFactory", step(factories) CreateFactory, loads Unmeasured),
];

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
/// 初めての `work` なら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: プロセスで初めての `work` なら最後のエラーが 0、二度目からは変えない @test(sake::guests dwfirst::the_default_host_matches_windows) @test(sake::guests dwfirstmon::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 済ませた印を付けた後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Work) -> Result<(), End>)]
pub(super) fn works(ctx: &mut Ctx<'_, '_, Dwrite>, work: Work) -> Result<(), End> {
    if ctx.dll_mut().first.does(work) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// 投げて失敗する: E_INVALIDARG。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: E_INVALIDARG。プロセスで初めて投げるなら最後のエラーが 0 @test(sake::guests dwfirst::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 済ませた印を付けた後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>) -> Result<Reply, End>)]
pub(super) fn thrown(ctx: &mut Ctx<'_, '_, Dwrite>) -> Result<Reply, End> {
    works(ctx, Work::Throw)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// 参照 1 の新しいオブジェクトを `face` のポインタで作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: 新しいオブジェクトのポインタ @test(sake::guests dwfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Face, Kind) -> Result<u32, End>)]
pub(super) fn created(ctx: &mut Ctx<'_, '_, Dwrite>, face: Face, kind: Kind) -> Result<u32, End> {
    let addr = ctx.com_object(interface(&kind, face))?;
    ctx.dll_mut().objects.insert(face, addr, kind);
    Ok(addr)
}

/// 新しいオブジェクトを自分のインターフェイスのポインタで作り、出力先へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)。出力先に書けなければ access violation
/// - 後: 参照 1 の新しいオブジェクトのポインタを `out` に書いて S_OK @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, WordOut, Kind) -> Result<Reply, End>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Dwrite>, out: WordOut, kind: Kind) -> Result<Reply, End> {
    let addr = created(ctx, Face::Main, kind)?;
    answered(ctx, out, addr)
}

/// ポインタを出力先へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: `out` に `addr` を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, WordOut, u32) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Dwrite>, out: WordOut, addr: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out.at(), &out.encoded(addr))? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// DWriteCreateFactory の借りる状態。
fn factories<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Factories<'a> {
    let process = ctx.process();
    Factories { guest: Guest::new(ctx.env(), process) }
}

impl Carry<Dwrite> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Result<u32, u32>, N>, End> {
        let reply = match self {
            Self::Unknown => {
                works(ctx, Work::Throw)?;
                Err(E_INVALIDARG)
            }
            Self::Factory { iid, isolated } => match factory_face(iid) {
                Some(face) => Ok(factory(ctx, face, isolated)?),
                None => Err(E_NOINTERFACE),
            },
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Result<u32, u32>, End> {
        Err(state("工場を作る頼みは後から届かない"))
    }
}

/// 面 `face` に答える工場。独立の種類は毎回新しく作り、共有の種類はプロセスで一つで、DLL 自身も参照を一つ持つ。
fn factory(ctx: &mut Ctx<'_, '_, Dwrite>, face: Face, isolated: bool) -> Result<u32, End> {
    if isolated {
        return created(ctx, face, Kind::Factory(Factory::default()));
    }
    let shared = if let Some(shared) = ctx.dll().shared {
        shared
    } else {
        let shared = created(ctx, Face::Main, Kind::Factory(Factory::default()))?;
        ctx.dll_mut().shared = Some(shared);
        shared
    };
    asked(ctx, "DWriteCreateFactory", shared, face)
}

/// オブジェクト `this` の `face` のポインタに、参照を一つ足して返す。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタか、COM の区画を作れなければ `End`
/// - 後: 面ごとに決まった一つのポインタ (無ければ作る)。参照の数は一つ増える @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 面の区画を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Face) -> Result<u32, End>)]
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, face: Face) -> Result<u32, End> {
    let addr = if let Some(addr) = ctx.dll().objects.face(this, face) {
        addr
    } else {
        let table = interface(kind_at(ctx, api, this)?, face);
        let addr = ctx.com_object(table)?;
        ctx.dll_mut().objects.add_face(ComObject(this), face, addr).ok_or(state("面を足す COM のオブジェクトが無い"))?;
        addr
    };
    referenced(ctx, api, this)?;
    Ok(addr)
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: まず出力先を NULL にする (書けなければ参照は増えない。レイアウトだけは初めに書かず、書けなくても参照が増える)。自分のインターフェイスのどの版も同じポインタ、工場と形式の IUnknown は別の一つのポインタを書き、参照を一つ増やして S_OK。他は E_NOINTERFACE。最後のエラーは変えない @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, WordOut)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Dwrite>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::QueryInterface";
    if !matches!(kind_at(ctx, API, this.0)?, Kind::Layout(_))
        && let Err(reply) = ctx.write_or_raise(out.at(), &out.encoded(0))?
    {
        return Ok(reply);
    }
    let read = ctx.read_or_raise::<[u8; 16]>(iid)?;
    let wanted = match read {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let face = match face_of(kind_at(ctx, API, this.0)?, wanted) {
        Ok(face) => face,
        Err(refused) => {
            return Ok(Reply::after(ctx.write_or_raise(out.at(), &out.encoded(0))?, Reply::Return(refused)));
        }
    };
    let addr = asked(ctx, API, this.0, face)?;
    Ok(Reply::after(ctx.write_or_raise(out.at(), &out.encoded(addr))?, Reply::Return(S_OK)))
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests dwfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    referenced(ctx, "IDWriteFactory::AddRef", this.0).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら全てのポインタを空け、持っていたものも放す (レイアウトの持つゲストのオブジェクトは Release を呼ぶ) @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwowner::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::Release";
    let grips = match kind_at(ctx, API, this.0)? {
        Kind::Layout(layout) => released_grips(layout),
        Kind::Format(format) => (format.sign != 0).then_some(Grip::Guest(format.sign)).into_iter().collect(),
        Kind::Factory(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => Vec::new(),
    };
    match dropped(ctx, API, this.0)? {
        0 => guests_released(ctx, &grips),
        left => Ok(Reply::Return(left)),
    }
}
