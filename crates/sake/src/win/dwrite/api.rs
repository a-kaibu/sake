//! dwrite の関数の表 (`DWriteCreateFactory`) と、全てのオブジェクトが共にする IUnknown の方法、オブジェクトを作る手順。
//!
//! どの作る方法も、出力先へまず NULL を書いてから引数を確かめる (Windows 実機 guest/dwfactory.golden・dwparams.golden の null out は、
//! 引数が誤っていても access violation)。

use super::cases::DwriteCase;
use super::first::Work;
use super::ids::{face_of, factory_face};
use super::object::{Face, Kind, interface};
use super::Dwrite;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;
use crate::win::ole32::shared::Dropped;
use crate::win::state;

/// 実装している dwrite の関数。
pub static APIS: [Api; 1] = [
    api!(Dwrite, "DWriteCreateFactory", dwrite_create_factory, loads Unmeasured),
];

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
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
fn created(ctx: &mut Ctx<'_, '_, Dwrite>, face: Face, kind: Kind) -> Result<u32, End> {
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
fn answered(ctx: &mut Ctx<'_, '_, Dwrite>, out: Va, addr: u32) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va)) -> Result<Reply, End>)]
fn dwrite_create_factory(ctx: &mut Ctx<'_, '_, Dwrite>, (kind, iid, out): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "DWriteCreateFactory";
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if kind != SHARED && kind != ISOLATED {
        return thrown(ctx);
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = factory_face(wanted) else { return Ok(Reply::Return(E_NOINTERFACE)) };
    if kind == ISOLATED {
        let addr = created(ctx, face, Kind::Factory { formats: 0 })?;
        return answered(ctx, out, addr);
    }
    let shared = if let Some(shared) = ctx.dll().shared {
        shared
    } else {
        let shared = created(ctx, Face::Main, Kind::Factory { formats: 0 })?;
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
fn asked(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, face: Face) -> Result<u32, End> {
    let addr = if let Some(addr) = ctx.dll().objects.face(this, face) {
        addr
    } else {
        let table = interface(ctx.dll().objects.kind_ref(this).ok_or(unsupported(api, DwriteCase::NotObject))?, face);
        let addr = ctx.com_object(table)?;
        ctx.dll_mut().objects.add_face(this, face, addr)?;
        addr
    };
    ctx.dll_mut().objects.add_ref(this, unsupported(api, DwriteCase::NotObject))?;
    Ok(addr)
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: まず出力先を NULL にする (書けなければ参照は増えない)。自分のインターフェイスのどの版も同じポインタ、工場と形式の IUnknown は別の一つのポインタを書き、参照を一つ増やして S_OK。他は E_NOINTERFACE。最後のエラーは変えない @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Dwrite>, (this, iid, out): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::QueryInterface";
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let found = face_of(ctx.dll().objects.kind_ref(this).ok_or(unsupported(API, DwriteCase::NotObject))?, wanted);
    let Some(face) = found else { return Ok(Reply::Return(E_NOINTERFACE)) };
    let addr = asked(ctx, API, this, face)?;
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
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll_mut().objects.add_ref(this, unsupported("IDWriteFactory::AddRef", DwriteCase::NotObject)).map(Reply::Return)
}

/// オブジェクト `this` の参照を一つ減らし、最後なら全てのポインタを空ける。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`
/// - 後: 残りの参照の数 (最後だったなら 0)。最後だった共有の工場は、次の共有の工場を新しく作るように忘れる @test(sake::guests dwowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, u32) -> Result<u32, End>)]
fn dropped(ctx: &mut Ctx<'_, '_, Dwrite>, this: u32) -> Result<u32, End> {
    match ctx.dll_mut().objects.release(this).ok_or(unsupported("IDWriteFactory::Release", DwriteCase::NotObject))? {
        Dropped::Left(left) => Ok(left),
        Dropped::Last(faces) => {
            for face in faces {
                if ctx.dll().shared == Some(face) {
                    ctx.dll_mut().shared = None;
                }
                ctx.free_com_object(face)?;
            }
            Ok(0)
        }
    }
}

/// 工場 `factory` の形式を一つ減らし、最後の形式なら、形式が持っていた工場の参照を放す。
///
/// # 契約
/// - 拒む: 工場をゲストが多く放して忘れていれば `End`
/// - 後: 形式の数が一つ減り、0 になれば参照も一つ減る @test(sake::guests dwowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場を忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, u32) -> Result<(), End>)]
fn unheld(ctx: &mut Ctx<'_, '_, Dwrite>, factory: u32) -> Result<(), End> {
    let Some(Kind::Factory { formats }) = ctx.dll_mut().objects.kind_mut(factory) else { return Err(unsupported("IDWriteTextFormat::Release", DwriteCase::NotObject)) };
    *formats = formats.checked_sub(1).ok_or(state("DirectWrite の工場の形式の数"))?;
    if *formats == 0 {
        dropped(ctx, factory)?;
    }
    Ok(())
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら全てのポインタを空ける。工場の最後の形式なら、形式が持っていた工場の参照も放す @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    let owner = match ctx.dll().objects.kind_ref(this) {
        Some(Kind::Format(format)) => Some(format.factory),
        Some(Kind::Factory { .. } | Kind::Params(_) | Kind::Substitution) | None => None,
    };
    let left = dropped(ctx, this)?;
    if left == 0 && let Some(factory) = owner {
        unheld(ctx, factory)?;
    }
    Ok(Reply::Return(left))
}
