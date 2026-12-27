//! 名前とパターンの照合 (PathMatchSpecW)。規則は Windows 実機 (guest/x64shell.golden の match) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{Length, read_units};
use sake::win::kernel32::ctype::upper;
use sake_shlwapi_core::spec::matches;

use super::Shlwapi;
use crate::cases::ShlwapiCase;

/// 照合の関数。
pub static APIS: [Api; 1] = [api!(Shlwapi, "PathMatchSpecW", portable path_match_spec_w)];

/// 大文字に揃えた、終わりの 0 の前までの文字列。
///
/// # 契約
/// - 拒む: NULL と読めない文字列は `Unsupported`
/// - 後: 単位ごとの大文字 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
fn folded(ctx: &mut Ctx<'_, '_, Shlwapi>, at: Va) -> Result<Vec<u16>, End> {
    let broken = || unsupported("PathMatchSpecW", ShlwapiCase::UnreadablePath);
    if at.get() == 0 {
        return Err(unsupported("PathMatchSpecW", ShlwapiCase::UnmeasuredNullPath));
    }
    let mut units = read_units(ctx.process(), ctx.env(), at.get(), Length::Terminated)?.ok_or_else(broken)?;
    units.pop();
    Ok(units.into_iter().map(upper).collect())
}

/// `PathMatchSpecW(名前, パターンの列)`。
///
/// # 契約
/// - 拒む: NULL と読めない文字列は `Unsupported`
/// - 後: [`matches`] なら TRUE、他は FALSE。最後のエラーは変えない @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn path_match_spec_w(ctx: &mut Ctx<'_, '_, Shlwapi>, (name, spec): (Va, Va)) -> Result<Reply, End> {
    let name = folded(ctx, name)?;
    let spec = folded(ctx, spec)?;
    Ok(Reply::Return(u32::from(matches(&name, &spec))))
}
