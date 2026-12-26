//! dwrite の関数の表 (`DWriteCreateFactory`) と、全てのオブジェクトが共にする IUnknown の方法、オブジェクトを作る手順。
//!
//! どの作る方法も、出力先へまず NULL を書いてから引数を確かめる (Windows 実機 guest/dwfactory.golden・dwparams.golden の null out は、
//! 引数が誤っていても access violation)。

use super::first::Work;
use super::ids::{face_of, factory_face};
use super::grips::{Grip, guests_released, released_grips};
use super::held::{dropped, kind_at, referenced};
use super::object::{Face, Factory, Kind, interface};
use super::Dwrite;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{ComObject, ValueType};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{S_OK, wanted_iid};

/// 実装している dwrite の関数。
pub static APIS: [Api; 1] = [
    api!(Dwrite, "DWriteCreateFactory", dwrite_create_factory, loads Unmeasured),
];

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
/// DWRITE_FACTORY_TYPE_SHARED。
const SHARED: u32 = 0;
/// DWRITE_FACTORY_TYPE_ISOLATED。
const ISOLATED: u32 = 1;

/// 初めての `work` なら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: プロセスで初めての `work` なら最後のエラーが 0、二度目からは変えない @test(sake::guests dwfirst::the_default_host_matches_windows) @test(sake::guests dwfirstmon::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows)
/// - 変える: ctx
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
/// - 変える: ctx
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 返す番地はどの値でも (載せるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, Kind) -> Result<Reply, End>)]
pub(super) fn made(ctx: &mut Ctx<'_, '_, Dwrite>, out: Va, kind: Kind) -> Result<Reply, End> {
    let addr = created(ctx, Face::Main, kind)?;
    answered(ctx, out, addr)
}

/// ポインタを出力先へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: `out` に `addr` を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, u32) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Dwrite>, out: Va, addr: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// DWriteCreateFactory — 工場を作る。
///
/// # 契約
/// - 拒む: IID を読めないか出力先に書けなければ access violation
/// - 後: まず出力先を NULL にする。知らない種類は E_INVALIDARG (プロセスで初めて投げるなら最後のエラーは 0)、IUnknown と IDWriteFactory から IDWriteFactory7 の他の IID は E_NOINTERFACE。共有の種類はプロセスで一つの工場で、DLL 自身も参照を一つ持つ。独立の種類は毎回新しい工場。成功は最後のエラーを変えない @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ValueType, Va, Va)) -> Result<Reply, End>)]
fn dwrite_create_factory(ctx: &mut Ctx<'_, '_, Dwrite>, (kind, iid, out): (ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "DWriteCreateFactory";
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if kind.0 != SHARED && kind.0 != ISOLATED {
        return thrown(ctx);
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = factory_face(wanted) else { return Ok(Reply::Return(E_NOINTERFACE)) };
    if kind.0 == ISOLATED {
        let addr = created(ctx, face, Kind::Factory(Factory::default()))?;
        return answered(ctx, out, addr);
    }
    let shared = if let Some(shared) = ctx.dll().shared {
        shared
    } else {
        let shared = created(ctx, Face::Main, Kind::Factory(Factory::default()))?;
        ctx.dll_mut().shared = Some(shared);
        shared
    };
    let addr = asked(ctx, API, shared, face)?;
    answered(ctx, out, addr)
}

/// オブジェクト `this` の `face` のポインタに、参照を一つ足して返す。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタか、COM の区画を作れなければ `End`
/// - 後: 面ごとに決まった一つのポインタ (無ければ作る)。参照の数は一つ増える @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Face) -> Result<u32, End>)]
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, face: Face) -> Result<u32, End> {
    let addr = if let Some(addr) = ctx.dll().objects.face(this, face) {
        addr
    } else {
        let table = interface(kind_at(ctx, api, this)?, face);
        let addr = ctx.com_object(table)?;
        ctx.dll_mut().objects.add_face(ComObject(this), face, addr)?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Dwrite>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::QueryInterface";
    let read = if matches!(kind_at(ctx, API, this.0)?, Kind::Layout(_)) { ctx.read_or_raise::<[u8; 16]>(iid)? } else { wanted_iid(ctx, iid, out)? };
    let wanted = match read {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let face = match face_of(kind_at(ctx, API, this.0)?, wanted) {
        Ok(face) => face,
        Err(refused) => {
            let reply = answered(ctx, out, 0)?;
            return Ok(if matches!(reply, Reply::Return(_)) { Reply::Return(refused) } else { reply });
        }
    };
    let addr = asked(ctx, API, this.0, face)?;
    answered(ctx, out, addr)
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    referenced(ctx, "IDWriteFactory::AddRef", this.0).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら全てのポインタを空け、持っていたものも放す (レイアウトの持つゲストのオブジェクトは Release を呼ぶ) @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
