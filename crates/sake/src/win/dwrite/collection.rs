//! システムの書体の集まり (IDWriteFontCollection から IDWriteFontCollection3) と、それを返す工場の方法。

use super::api::{answered, created, made, works};
use super::cases::DwriteCase;
use super::factory::{begun, string};
use super::first::Work;
use super::fonts::{self, FAMILIES, FamilyRow, Look};
use super::held::{collection_of, dropped, face_of, factory_mut, referenced, used};
use super::object::{Face, Home, Kind};
use super::text::measured;
use super::Dwrite;
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;

/// E_FAIL: 並びの外の番号。
pub(super) const E_FAIL: u32 = 0x8000_4005;

/// 機械の書体の家族の並び。
///
/// # 契約
/// - 拒む: 書体の並びを測っていないコードページの機械なら `End`
/// - 後: 1252 の機械の並び @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 名前はどの並びでも (止めるときに写すだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str) -> Result<&[FamilyRow], End>)]
fn families(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str) -> Result<&'static [FamilyRow], End> {
    match ctx.core().code_page {
        CodePage::Western => Ok(&FAMILIES),
        CodePage::Japanese => Err(unsupported(api, DwriteCase::JapaneseFonts)),
    }
}

/// システムの書体の集まりを新しく作り、`out` へ書く。
///
/// # 契約
/// - 拒む: 工場でないポインタか、書体の並びを測っていないコードページの機械なら `End`。書けない出力先なら access violation
/// - 後: 毎回新しい集まり。プロセスで初めての形式か集まりか、工場ごとに初めての更新を確かめる呼び出し (`check` が 0 でない) なら最後のエラーが 0 @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests dwfirstlist::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場の参照を増やした後で、区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Va, u32)) -> Result<Reply, End>)]
fn gathered(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, out, check): (u32, Va, u32)) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, this, out)? {
        return Ok(reply);
    }
    families(ctx, api)?;
    works(ctx, Work::Format)?;
    if check != 0 && !core::mem::replace(&mut factory_mut(ctx, api, this)?.checked, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    used(ctx, api, this)?;
    made(ctx, out, Kind::Collection { factory: this })
}

/// IDWriteFactory::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタか、書体の並びを測っていないコードページの機械なら `End`。書けない出力先なら access violation
/// - 後: 新しい集まりを書いて S_OK @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, check): (u32, Va, u32)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory::GetSystemFontCollection", (this, out, check))
}

/// IDWriteFontCollection::GetFontFamilyCount。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`
/// - 後: 家族の数 @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_font_family_count(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontCollection::GetFontFamilyCount";
    collection_of(ctx, API, this)?;
    measured(families(ctx, API)?.len()).map(Reply::Return)
}

/// 集まり `this` の家族 `row` を新しく作る。
///
/// # 契約
/// - 拒む: 集まりでないポインタか、COM の区画を作れなければ `End`
/// - 後: 集まりの参照を一つ持つ、参照 1 の家族のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 集まりの参照を増やした後で、区画を作る途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, &FamilyRow) -> Result<u32, End>)]
fn family_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, row: &'static FamilyRow) -> Result<u32, End> {
    referenced(ctx, api, this)?;
    created(ctx, Face::Main, Kind::Family { collection: this, row })
}

/// IDWriteFontCollection::GetFontFamily。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`。書けない出力先なら access violation
/// - 後: まず出力先を NULL にする。並びの中の番号なら新しい家族を書いて S_OK、外なら E_FAIL。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 家族を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_family(ctx: &mut Ctx<'_, '_, Dwrite>, (this, index, out): (u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontCollection::GetFontFamily";
    collection_of(ctx, API, this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let Some(row) = at(families(ctx, API)?, index) else { return Ok(Reply::Return(E_FAIL)) };
    let family = family_made(ctx, API, this, row)?;
    answered(ctx, out, family)
}

/// 並び `rows` の `index` 番目。
///
/// # 契約
/// - 拒む: 並びの外なら `None`
/// - 後: その番号の要素 @test(sake::guests dwobj::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(&[T], u32) -> Option<&T>)]
pub(super) fn at<T>(rows: &[T], index: u32) -> Option<&T> {
    rows.get(usize::try_from(index).ok()?)
}

/// 探した番号を `index` へ、在るかを `exists` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら access violation
/// - 後: 在れば番号と 1、無ければ 0xFFFFFFFF と 0 @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (Va, Va), Option<usize>) -> Result<Result<(), Reply>, End>)]
pub(super) fn found(ctx: &mut Ctx<'_, '_, Dwrite>, (index, exists): (Va, Va), position: Option<usize>) -> Result<Result<(), Reply>, End> {
    let number = position.map_or(Ok(u32::MAX), measured)?;
    if let Err(reply) = ctx.write_or_raise(index, &number.to_le_bytes())? {
        return Ok(Err(reply));
    }
    ctx.write_or_raise(exists, &u32::from(position.is_some()).to_le_bytes())
}

/// IDWriteFontCollection::FindFamilyName。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`。読めない名前と書けない出力先は access violation
/// - 後: どれかの地域の名前が、大文字と小文字を区別せずに同じ家族の番号と 1、無ければ 0xFFFFFFFF と 0 を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn find_family_name(ctx: &mut Ctx<'_, '_, Dwrite>, (this, name, index, exists): (u32, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontCollection::FindFamilyName";
    collection_of(ctx, API, this)?;
    if let Err(reply) = found(ctx, (index, exists), None)? {
        return Ok(reply);
    }
    let name = match string(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let position = fonts::family_named(families(ctx, API)?, &name);
    Ok(found(ctx, (index, exists), position)?.err().unwrap_or(Reply::Return(S_OK)))
}

/// 家族 `home` の書体 `look` を新しく作り、`out` へ書いて S_OK を返す。
///
/// # 契約
/// - 拒む: 家族か集まりをゲストが多く放して忘れていれば `End`。書けない出力先なら access violation
/// - 後: 集まりと家族の参照を一つずつ持つ、参照 1 の書体のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で、区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, Va, (Home, Look)) -> Result<Reply, End>)]
pub(super) fn font_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, out: Va, (home, look): (Home, Look)) -> Result<Reply, End> {
    referenced(ctx, api, home.collection)?;
    referenced(ctx, api, home.family)?;
    made(ctx, out, Kind::Font { home, look })
}

/// IDWriteFontCollection::GetFontFromFontFace。
///
/// # 契約
/// - 拒む: 集まりでないポインタか、書体の実体でない `face` か、集まりに無い実体なら `End`。NULL の `face` と書けない出力先は access violation
/// - 後: 実体と鍵の同じ書体を、新しい家族と共に作って書く。他の工場の実体も受ける。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 家族を作った後で、書体を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_from_font_face(ctx: &mut Ctx<'_, '_, Dwrite>, (this, face, out): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontCollection::GetFontFromFontFace";
    collection_of(ctx, API, this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.read_or_raise::<u32>(face)? {
        return Ok(reply);
    }
    let key = face_of(ctx, API, face.get())?.look.key();
    let (row, look) = fonts::font_of(families(ctx, API)?, key).ok_or(unsupported(API, DwriteCase::StrangeFace))?;
    let family = family_made(ctx, API, this, row)?;
    let reply = font_made(ctx, API, out, (Home { collection: this, family }, look))?;
    dropped(ctx, API, family)?;
    Ok(reply)
}
