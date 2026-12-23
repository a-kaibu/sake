//! システムの書体の集まり (IDWriteFontCollection から IDWriteFontCollection3) と、それを返す工場の方法。

use super::api::{answered, created, made, works};
use super::cases::DwriteCase;
use super::factory::{begun, string};
use super::first::Work;
use super::fonts::{self, FamilyRow, JAPANESE, Look, WESTERN};
use super::held::{dropped, face_at, factory_mut, kind_at, referenced};
use super::object::{Asked, Face, Home, Kind, Model};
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

/// 集まり `this` の家族の並び。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`
/// - 後: 機械の ANSI コードページと、分け方と、更新を確かめた後かで決まる並び @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwfresh::the_default_host_matches_windows) @test(sake::guests dwtypo::the_default_host_matches_windows) @test(sake::guests dwtypofresh::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<&[FamilyRow], End>)]
pub(super) fn families(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'static [FamilyRow], End> {
    let Kind::Collection { model, renewed, .. } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(rows(ctx.core().code_page, *model, *renewed))
}

/// 工場 `factory` のいつもの集まり ([`Asked::USUAL`]) の家族の並び。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`
/// - 後: 更新を確かめた工場なら、確かめた後の並び @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<&[FamilyRow], End>)]
pub(super) fn usual_families(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32) -> Result<&'static [FamilyRow], End> {
    let Kind::Factory(body) = kind_at(ctx, api, factory)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(rows(ctx.core().code_page, Asked::USUAL.model, body.checked))
}

/// 機械の、分け方 `model` の家族の並び。
///
/// # 契約
/// - 後: 機械の ANSI コードページと、分け方と、更新を確かめた後かで決まる並び @test(sake::guests dwfonts::the_default_host_matches_windows)
#[flux_rs::spec(fn(CodePage, Model, bool) -> &[FamilyRow])]
const fn rows(page: CodePage, model: Model, renewed: bool) -> &'static [FamilyRow] {
    let machine = match page {
        CodePage::Western => &WESTERN,
        CodePage::Japanese => &JAPANESE,
    };
    match (model, renewed) {
        (Model::Shapes, false) => machine.shapes,
        (Model::Shapes, true) => machine.shapes_renewed,
        (Model::Typographic, false) => machine.typographic,
        (Model::Typographic, true) => machine.typographic_renewed,
    }
}

/// 工場 `factory` の、求め方 `asked` のシステムの書体の集まりに、参照を一つ足す。
///
/// # 契約
/// - 拒む: 工場でないポインタか、COM の区画を作れなければ `End`
/// - 後: 同じ求め方の集まりが生きていれば同じポインタ、無ければ工場の参照を一つ持つ、参照 1 の新しい集まり @test(sake::guests dwcollect::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場の参照を増やした後で、区画を作る途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Asked) -> Result<u32, End>)]
pub(super) fn system_collection(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, asked: Asked) -> Result<u32, End> {
    let body = factory_mut(ctx, api, factory)?;
    let renewed = body.checked;
    if let Some((_, known)) = body.collections.iter().find(|(known, _)| *known == asked).copied() {
        referenced(ctx, api, known)?;
        return Ok(known);
    }
    referenced(ctx, api, factory)?;
    let collection = created(ctx, Face::Main, Kind::Collection { factory, model: asked.model, renewed })?;
    factory_mut(ctx, api, factory)?.collections.push((asked, collection));
    Ok(collection)
}

/// 更新を確かめた呼び出しが残す最後のエラー。変えなければ `None`。
///
/// # 契約
/// - 拒む: 最後のエラーを変えない場合 (CI の Windows Server の二度目から) は `None`
/// - 後: 工場で初めてなら 0。二度目からは、CI の Windows Server は変えず、808 の Windows 11 は 3 (登録された置き場所の一つが無い) @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests dwcollect_matches_japanese_windows)
///
/// 篩型で絞らない: 場合を分けるだけ
#[flux_rs::spec(fn(bool, CodePage) -> Option<WinError>)]
const fn left_by_check(first: bool, machine: CodePage) -> Option<WinError> {
    match (first, machine) {
        (true, CodePage::Western | CodePage::Japanese) => Some(WinError::SUCCESS),
        (false, CodePage::Western) => None,
        (false, CodePage::Japanese) => Some(WinError::PATH_NOT_FOUND),
    }
}

/// システムの書体の集まりを `out` へ書く。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: [`system_collection`] の集まり。プロセスで初めての形式か集まりなら最後のエラーが 0、更新を確かめる呼び出し (`check` が 0 でない) なら最後のエラーは [`left_by_check`]。初めて更新を確かめた工場は、それまでの集まりを分け合うのをやめる @test(sake::guests dwfirstchecked::the_default_host_matches_windows) @test(sake::guests dwfirstlist::the_default_host_matches_windows) @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場の参照を増やした後で、区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Va, u32), Asked) -> Result<Reply, End>)]
fn gathered(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, out, check): (u32, Va, u32), asked: Asked) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, this, out)? {
        return Ok(reply);
    }
    works(ctx, Work::Format)?;
    if check != 0 {
        let body = factory_mut(ctx, api, this)?;
        let first = !core::mem::replace(&mut body.checked, true);
        if first {
            body.collections.clear();
        }
        if let Some(error) = left_by_check(first, ctx.core().code_page) {
            ctx.set_last_error(error)?;
        }
    }
    let collection = system_collection(ctx, api, this, asked)?;
    families(ctx, api, collection)?;
    answered(ctx, out, collection)
}

/// 番号の家族の分け方。
///
/// # 契約
/// - 後: 0 は活字の家族、他は太さ・幅・傾き @kani(dwrite_family_models) @test(sake::guests dwcollect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (場合を分けるだけ)
#[flux_rs::spec(fn(u32) -> Model)]
pub(super) const fn model_of(number: u32) -> Model {
    if number == 0 { Model::Typographic } else { Model::Shapes }
}

/// IDWriteFactory::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out, check): (u32, Va, u32)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory::GetSystemFontCollection", (this, out, check), Asked::USUAL)
}

/// IDWriteFactory3::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 太さ・幅・傾きの分け方の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_3(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, out, check): (u32, u32, Va, u32)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory3::GetSystemFontCollection", (this, out, check), Asked { remote: remote != 0, model: Model::Shapes })
}

/// IDWriteFactory6::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた分け方 ([`model_of`]) の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_6(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, model, out): (u32, u32, u32, Va)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory6::GetSystemFontCollection", (this, out, 0), Asked { remote: remote != 0, model: model_of(model) })
}

/// IDWriteFactory7::GetSystemFontCollection。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 頼まれた分け方 ([`model_of`]) の集まりを書いて S_OK @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_system_font_collection_7(ctx: &mut Ctx<'_, '_, Dwrite>, (this, remote, model, out): (u32, u32, u32, Va)) -> Result<Reply, End> {
    gathered(ctx, "IDWriteFactory7::GetSystemFontCollection", (this, out, 0), Asked { remote: remote != 0, model: model_of(model) })
}

/// IDWriteFontCollection2::GetFontFamilyModel。
///
/// # 契約
/// - 拒む: 集まりでないポインタなら `End`
/// - 後: 活字の家族なら 0、太さ・幅・傾きなら 1 @test(sake::guests dwcollect::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_font_family_model(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDWriteFontCollection2::GetFontFamilyModel";
    let Kind::Collection { model, .. } = kind_at(ctx, API, this)? else { return Err(unsupported(API, DwriteCase::NotObject)) };
    Ok(Reply::Return(match model {
        Model::Typographic => 0,
        Model::Shapes => 1,
    }))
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
    measured(families(ctx, API, this)?.len()).map(Reply::Return)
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
pub(super) fn family_made(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, row: &'static FamilyRow) -> Result<u32, End> {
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
    let rows = families(ctx, API, this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let Some(row) = at(rows, index) else { return Ok(Reply::Return(E_FAIL)) };
    let family = family_made(ctx, API, this, row)?;
    answered(ctx, out, family)
}

/// 並び `rows` の `index` 番目。
///
/// # 契約
/// - 拒む: 並びの外なら `None`
/// - 後: その番号の要素 @kani(dwrite_row_index) @test(sake::guests dwobj::the_default_host_matches_windows)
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
    let rows = families(ctx, API, this)?;
    if let Err(reply) = found(ctx, (index, exists), None)? {
        return Ok(reply);
    }
    let name = match string(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let position = fonts::family_named(rows, &name);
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
    let rows = families(ctx, API, this)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.read_or_raise::<u32>(face)? {
        return Ok(reply);
    }
    let key = face_at(ctx, API, face.get())?.look.key();
    let (row, look) = fonts::font_of(rows, key).ok_or(unsupported(API, DwriteCase::StrangeFace))?;
    let family = family_made(ctx, API, this, row)?;
    let reply = font_made(ctx, API, out, (Home { collection: this, family }, look))?;
    dropped(ctx, API, family)?;
    Ok(reply)
}
