//! dwrite の関数の表 (`DWriteCreateFactory`) と、全てのオブジェクトが共にする IUnknown の方法、オブジェクトを作る手順。
//!
//! どの作る方法も、出力先へまず NULL を書いてから引数を確かめる (Windows 実機 guest/dwfactory.golden・dwparams.golden の null out は、
//! 引数が誤っていても access violation)。

use sake_dwrite_core::analysis::numbers::rules::Digits;
use sake::win::Reply;
use sake::win::callback::Arg;
use super::first::Work;
use sake_dwrite_core::unknown::ids::{Class, E_NOINTERFACE, factory_face};
use sake_dwrite_core::unknown::{Own, Owners, Table};
use sake_dwrite_core::touching::Touch;
use sake_dwrite_core::layout::grips::{Grip, released_grips};
use super::held::{dropped, kind_at, referenced};
use super::object::{Face, Factory, Kind, interface};
use super::Dwrite;
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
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

/// オブジェクト `object` の方法 `slot` の呼び先と、this を足した引数。
///
/// # 契約
/// - 失敗: 読めない表は例外の返り方
/// - 後: 呼び先と、先頭が `object` の引数 @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwdraw::the_default_host_matches_windows)
pub(super) fn aimed(ctx: &mut Ctx<'_, '_, Dwrite>, object: u32, slot: u32, args: Vec<Arg>) -> Result<Result<(u32, Vec<Arg>), Reply>, End> {
    let target = match ctx.method_at(ComObject(object), slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok((target, core::iter::once(Arg::Value(object)).chain(args).collect())))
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

/// IUnknown の方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn owners<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Owners<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Owners { table: dwrite, guest: Guest::new(env, process) }
}

impl Table for Dwrite {
    fn class(&self, this: ComObject) -> Option<Class> {
        Some(match self.objects.kind_ref(this.0)? {
            Kind::Factory(_) => Class::Factory,
            Kind::Format(_) => Class::Format,
            Kind::Layout(_) => Class::Layout,
            Kind::Sign(_) => Class::Sign,
            Kind::Params(_) => Class::Params,
            Kind::Substitution(_) => Class::Substitution,
            Kind::Interop { .. } => Class::Interop,
            Kind::Fallback { .. } => Class::Fallback,
            Kind::Collection { .. } => Class::Collection,
            Kind::Family { .. } => Class::Family,
            Kind::List { .. } => Class::List,
            Kind::Font { .. } => Class::Font,
            Kind::FontFace { .. } => Class::FontFace,
            Kind::File { .. } => Class::File,
            Kind::Analyzer => Class::Analyzer,
            Kind::Loader => Class::Loader,
            Kind::Strings(_) => Class::Strings,
        })
    }

    fn digits(&self, this: ComObject) -> Option<Digits> {
        match self.objects.kind_ref(this.0) {
            Some(Kind::Substitution(digits)) => Some(*digits),
            Some(Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Sign(_) | Kind::Params(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_)) | None => None,
        }
    }

    fn grips(&self, this: ComObject) -> Vec<Grip> {
        match self.objects.kind_ref(this.0) {
            Some(Kind::Layout(layout) | Kind::Sign(layout)) => released_grips(layout),
            Some(Kind::Format(format)) => (format.sign != 0).then_some(Grip::Guest(format.sign)).into_iter().collect(),
            Some(Kind::Factory(_) | Kind::Params(_) | Kind::Substitution(_) | Kind::Interop { .. } | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Analyzer | Kind::Strings(_)) | None => Vec::new(),
        }
    }
}

impl Carry<Dwrite> for Own {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let reply = match self {
            Self::AddRef(this) => referenced(ctx, "IDWriteFactory::AddRef", this.0)?,
            Self::Face(this, face) => asked(ctx, "IDWriteFactory::QueryInterface", this.0, face)?,
            Self::Drop(this) => dropped(ctx, "IDWriteFactory::Release", this.0)?,
            Self::Release(object) => return Touch::Release(object).carry(ctx, keep),
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<u32, End> {
        Touch::received(arrived)
    }
}
