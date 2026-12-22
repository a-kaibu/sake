//! DirectWrite のオブジェクトの間の参照: 誰が誰を持つかと、最後の参照を放したときの後始末。
//!
//! Windows 実機 (guest/dwowner.golden・dwobj.golden・dwhold.golden) の参照の数の規則:
//! - 生きている形式とシステムの書体の集まりは、合わせて一つ、工場の参照を持つ。書体の実体は一つごとに一つ持つ。
//! - 家族は集まりを、書体と一覧は集まりと家族を、書体の実体はファイルを持つ。文字列とファイルと、ファイルの読み手は何も持たない。
//! - 書体の実体は、同じ工場で鍵の同じ書体なら一つを分け合う。

use kome::Resource;

use super::Dwrite;
use super::cases::DwriteCase;
use super::fonts::{FaceKey, FamilyRow, Look};
use super::object::{Factory, FontFace, Home, Kind};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::ole32::shared::Dropped;
use crate::win::state;

/// 最後の参照を放したオブジェクトが持っていたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owned {
    /// オブジェクトの参照一つ。
    Object(u32),
    /// 工場の、形式と集まりが合わせて持つ参照の一人分。
    User(u32),
    /// 工場の書体の実体の一つと、その参照。
    Face(u32, FaceKey),
    /// ゲストのメモリの区画。
    Block(u32),
}

/// `kind` が持つもの。
///
/// # 契約
/// - 後: 種類ごとの持ち物 (放す順の逆) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
fn owned(kind: &Kind) -> Vec<Owned> {
    match kind {
        Kind::Factory(_) | Kind::Params(_) | Kind::Substitution | Kind::Loader | Kind::Strings(_) => Vec::new(),
        Kind::Format(format) => vec![Owned::User(format.factory)],
        Kind::Collection { factory } => vec![Owned::User(*factory)],
        Kind::Family { collection, .. } => vec![Owned::Object(*collection)],
        Kind::List { home, .. } | Kind::Font { home, .. } => vec![Owned::Object(home.collection), Owned::Object(home.family)],
        Kind::FontFace(face) => vec![Owned::Object(face.file), Owned::Face(face.factory, face.look.key())],
        Kind::File { key, .. } => vec![Owned::Block(*key)],
    }
}

/// ポインタ `this` のオブジェクトの種類と状態。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`
/// - 後: 種類と状態を貸す @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<&Kind, End>)]
pub(super) fn kind_at<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a Kind, End> {
    ctx.dll().objects.kind_ref(this).ok_or(unsupported(api, DwriteCase::NotObject))
}

/// 集まり `this` の工場。
///
/// # 契約
/// - 拒む: 集まりのポインタでなければ `End`
/// - 後: 作った工場 @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<u32, End>)]
pub(super) fn collection_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<u32, End> {
    let Kind::Collection { factory } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(*factory)
}

/// 家族 `this` の表の行と置き場所。
///
/// # 契約
/// - 拒む: 家族のポインタでなければ `End`
/// - 後: 表の家族と、集まりと自分のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<(&FamilyRow, Home), End>)]
pub(super) fn family_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(&'static FamilyRow, Home), End> {
    let Kind::Family { collection, row } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok((row, Home { collection: *collection, family: this }))
}

/// 書体 `this` の表の行と足した模倣、置き場所。
///
/// # 契約
/// - 拒む: 書体のポインタでなければ `End`
/// - 後: 書体と、集まりと家族のポインタ @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<(Look, Home), End>)]
pub(super) fn font_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(Look, Home), End> {
    let Kind::Font { home, look } = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok((*look, *home))
}

/// 書体の実体 `this`。
///
/// # 契約
/// - 拒む: 書体の実体のポインタでなければ `End`
/// - 後: 実体の写し @test(sake::guests dwface::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &str, u32) -> Result<FontFace, End>)]
pub(super) fn face_of(ctx: &Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<FontFace, End> {
    let Kind::FontFace(face) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(*face)
}

/// 工場 `this` の状態を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: 工場のポインタでなければ `End`
/// - 後: 工場の状態を貸す @test(sake::guests dwowner::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<&mut Factory, End>)]
pub(super) fn factory_mut<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<&'a mut Factory, End> {
    let Some(Kind::Factory(factory)) = ctx.dll_mut().objects.kind_mut(this) else { return Err(unsupported(api, DwriteCase::NotObject)) };
    Ok(factory)
}

/// オブジェクト `this` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 増やした後の数 @test(sake::guests dwfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<u32, End>)]
pub(super) fn referenced(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<u32, End> {
    ctx.dll_mut().objects.add_ref(this, unsupported(api, DwriteCase::NotObject))
}

/// 工場 `this` の形式か集まりを一つ増やす。初めての一つなら工場の参照を一つ持つ。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 数が一つ増え、0 だったなら参照も一つ増える @test(sake::guests dwowner::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を増やした後で、参照の数があふれて止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<(), End>)]
pub(super) fn used(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<(), End> {
    let factory = factory_mut(ctx, api, this)?;
    factory.users = factory.users.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    if factory.users == 1 {
        referenced(ctx, api, this)?;
    }
    Ok(())
}

/// オブジェクト `this` の参照を一つ減らす。最後なら全てのポインタを空け、持っていたものも放す。
///
/// # 契約
/// - 拒む: DirectWrite のオブジェクトでないポインタか、持ち物をゲストが多く放して忘れていれば `End`
/// - 後: 残りの参照の数 (最後だったなら 0)。最後だった共有の工場は、次の共有の工場を新しく作るように忘れる @test(sake::guests dwowner::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ポインタはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32) -> Result<u32, End>)]
pub(super) fn dropped(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32) -> Result<u32, End> {
    let mut first = None;
    let mut pending = vec![Owned::Object(this)];
    while let Some(next) = pending.pop() {
        let object = match next {
            Owned::Object(object) => object,
            Owned::User(factory) => {
                let body = factory_mut(ctx, api, factory)?;
                body.users = body.users.checked_sub(1).ok_or(state("DirectWrite の工場の形式と集まりの数"))?;
                if body.users != 0 {
                    continue;
                }
                factory
            }
            Owned::Face(factory, key) => {
                factory_mut(ctx, api, factory)?.faces.retain(|(known, _)| *known != key);
                factory
            }
            Owned::Block(base) => {
                ctx.free_surface_memory(Va::new(base))?;
                continue;
            }
        };
        let holds = owned(kind_at(ctx, api, object)?);
        let left = match ctx.dll_mut().objects.release(object).ok_or(unsupported(api, DwriteCase::NotObject))? {
            Dropped::Left(left) => left,
            Dropped::Last(faces) => {
                for face in faces {
                    if ctx.dll().shared == Some(face) {
                        ctx.dll_mut().shared = None;
                    }
                    ctx.free_com_object(face)?;
                }
                pending.extend(holds);
                0
            }
        };
        first.get_or_insert(left);
    }
    first.ok_or(state("DirectWrite の放したオブジェクト"))
}
