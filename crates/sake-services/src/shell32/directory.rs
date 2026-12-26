//! 途中ごとディレクトリを作る (shell32 の `SHCreateDirectory`・`SHCreateDirectoryExA`・`SHCreateDirectoryExW`)。
//! 規則は guest/shmkdir.golden。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::folders::Chars;
use sake_shell32_core::mkdir;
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

/// ディレクトリが在る (作れたか、前から在った) 答えか。
const fn settled(error: WinError) -> bool {
    matches!(error, WinError::SUCCESS | WinError::ALREADY_EXISTS)
}

/// 全体を作った答え `error` の後に、上から順に作るか。長すぎる道筋は何も作らない (guest/shmkdir.golden の length)。
const fn walks(error: WinError) -> bool {
    !settled(error) && !matches!(error, WinError::FILENAME_EXCED_RANGE)
}

/// 道筋を途中ごと作り、Windows のエラー番号を返して最後のエラーにも書く。
///
/// # 契約
/// - 拒む: [`needs::read_units`]・[`needs::create_directory`] の拒むもの、持ち主のある失敗 (持ち主に知らせる窓が出るかは
///   測っていない)
/// - 後: NULL・空・相対の名前は ERROR_BAD_PATHNAME、他は全体を作った答え。作れないときは
///   [`mkdir::steps`] の順に作った最後の答えで、在る以外の失敗があればそこで終える @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで作って止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Hwnd, Va, Chars, Va) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, owner: Hwnd, path: Va, chars: Chars, security: Va) -> Result<Reply, End> {
    let name = if path.get() == 0 {
        Vec::new()
    } else {
        match needs::read_units(ctx, api, path.get(), chars)? {
            Ok(units) => units,
            Err(reply) => return Ok(reply),
        }
    };
    let head = |at| name.get(at).copied().absent(Absent::PastEnd, 0);
    let error = if mkdir::relative(head(0), head(1)) {
        WinError::BAD_PATHNAME
    } else {
        needs::check_security(ctx, api, security.get())?;
        // まず全体を作り、作れなければ上から順に作る。
        let mut error = needs::create_directory(ctx, api, &name)?;
        if walks(error) {
            for step in mkdir::steps(&name) {
                error = needs::create_directory(ctx, api, step)?;
                if !settled(error) {
                    break;
                }
            }
        }
        error
    };
    if owner.0 != 0 && error != WinError::SUCCESS {
        return Err(unsupported(api, Shell32Case::OwnedFailure));
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(error.number()))
}
