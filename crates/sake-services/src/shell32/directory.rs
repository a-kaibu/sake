//! 途中ごとディレクトリを作る (shell32 の `SHCreateDirectory`・`SHCreateDirectoryExA`・`SHCreateDirectoryExW`)。
//! 規則は guest/shmkdir.golden。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::folders::Chars;
use crate::shell32::cases::Shell32Case;
use crate::shell32::{Shell32, needs};

/// 途中ごとディレクトリを作る関数。
pub static APIS: [Api; 3] = [
    api!(Shell32, "SHCreateDirectory", sh_create_directory),
    api!(Shell32, "SHCreateDirectoryExA", sh_create_directory_ex_a),
    api!(Shell32, "SHCreateDirectoryExW", sh_create_directory_ex_w),
];

/// `SHCreateDirectory(持ち主, 道筋)` (UTF-16)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va)) -> Result<Reply, End>)]
fn sh_create_directory(ctx: &mut Ctx<'_, '_, Shell32>, (owner, path): (Hwnd, Va)) -> Result<Reply, End> {
    create(ctx, "SHCreateDirectory", owner, path, Chars::Wide, Va::new(0))
}

/// `SHCreateDirectoryExA(持ち主, 道筋, セキュリティ属性)` (既定の ANSI コードページ)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn sh_create_directory_ex_a(ctx: &mut Ctx<'_, '_, Shell32>, (owner, path, security): (Hwnd, Va, Va)) -> Result<Reply, End> {
    create(ctx, "SHCreateDirectoryExA", owner, path, Chars::Ansi, security)
}

/// `SHCreateDirectoryExW(持ち主, 道筋, セキュリティ属性)` (UTF-16)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn sh_create_directory_ex_w(ctx: &mut Ctx<'_, '_, Shell32>, (owner, path, security): (Hwnd, Va, Va)) -> Result<Reply, End> {
    create(ctx, "SHCreateDirectoryExW", owner, path, Chars::Wide, security)
}

/// 道筋を途中ごと作り、Windows のエラー番号を返して最後のエラーにも書く。
///
/// # 契約
/// - 拒む: [`needs::create_tree`] の拒むもの、持ち主のある失敗 (持ち主に知らせる窓が出るかは測っていない)
/// - 後: 作れれば 0、他はエラー番号 @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Hwnd, Va, Chars, Va) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, owner: Hwnd, path: Va, chars: Chars, security: Va) -> Result<Reply, End> {
    let error = match needs::create_tree(ctx, api, path.get(), chars, security.get())? {
        Ok(error) => error,
        Err(reply) => return Ok(reply),
    };
    if owner.0 != 0 && error != WinError::SUCCESS {
        return Err(unsupported(api, Shell32Case::OwnedFailure));
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(error.number()))
}
