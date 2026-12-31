//! 途中ごとディレクトリを作る shell32 の関数が頼むこと: ゲストの名前を UTF-16 で読み、ディレクトリを一つずつ作る。
//! 作る順の組み立ては `sake-shell32-core` の `mkdir`。規則は guest/shmkdir.golden。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::path::{PathError, decode};
use sake::win::portable::SecurityIn;
use sake::win::step::ended;
use crate::folders::{Chars, read_name, read_name_units};
use crate::names::name_page;

/// 名前 `name` の単位を読む (終わりの 0 を含めない)。A 版は既定の ANSI コードページで読む。
///
/// # 契約
/// - 拒む: NULL と MAX_PATH を超える名前、読めない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の単位。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Result<Vec<u16>, Reply>, End>)]
pub fn read_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Result<Vec<u16>, Reply>, End> {
    let at = ctx.at();
    Ok(match chars {
        Chars::Ansi => match read_name(ctx.process(), ctx.env(), at, api, name)? {
            Ok(bytes) => match decode(&bytes, name_page(ctx)) {
                Ok(units) => Ok(units),
                Err(error) => return Err(refused(api, error)),
            },
            Err(reply) => Err(reply),
        },
        Chars::Wide => match read_name_units(ctx, api, name)? {
            Ok(text) => Ok(text.units().to_vec()),
            Err(reply) => Err(reply),
        },
    })
}

/// 扱わない名前の形の `End`。
#[must_use]
pub fn refused(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => unsupported(api, Kernel32Case::PathWithoutName),
    }
}

/// セキュリティ属性 `security` (番地) が記述子の無いものか確かめる。
///
/// # 契約
/// - 拒む: [`security::plain_security`] の拒むもの
/// - 後: NULL か記述子の無い属性なら `Ok(())` @test(sake::guests shmkdir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, SecurityIn) -> Result<(), End>)]
pub fn check_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: SecurityIn) -> Result<(), End> {
    crate::folders::plain_security(ctx, api, security)
}

/// 単位の名前 `units` のディレクトリを一つ作り、そのエラー (作れば成功) を答える。
///
/// # 契約
/// - 拒む: 扱わない形の名前と根は `api` の `Unsupported`
/// - 後: 名前の失敗はそのエラー、道筋が 248 単位以上なら ERROR_FILENAME_EXCED_RANGE、在れば ERROR_ALREADY_EXISTS
///   @test(sake::guests shmkdir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u16]) -> Result<WinError, End>)]
pub fn create_directory_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<WinError, End> {
    match sake_winfiles::spelled::create(ctx, units) {
        Ok(Ok(())) => Ok(WinError::SUCCESS),
        Ok(Err(error)) => Ok(error),
        Err(halt) => Err(ended(api, halt)),
    }
}
