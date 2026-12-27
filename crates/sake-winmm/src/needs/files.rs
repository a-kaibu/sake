//! 名前からファイルと、ゲストの文字列・塊の入れ物を用意する。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::run::CodePage;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake_kernel32::folders::read_name_units;
use sake_kernel32::lookup;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::{ansi, western_fit, wide};
use sake::win::Reply;
use super::super::Winmm;

/// mmio の手続きと kernel32 の関数の、ゲストから呼べる入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// winmm の中の mmio の手続き (mmioInstallIOProc が答える番地)。
    Procedure(&'static str),
    /// kernel32 の関数。
    Kernel(&'static str),
}

/// 入口 `entry` の番地。
///
/// # 契約
/// - 拒む: 入口が尽きたら `Unsupported`、kernel32 に無い名前なら `End`
/// - 後: 同じ入口なら同じ番地 @test(sake::guests mmioproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Entry) -> Result<u32, End>)]
pub fn entry(ctx: &mut Ctx<'_, '_, Winmm>, entry: Entry) -> Result<u32, End> {
    let (win, _) = ctx.whole();
    match entry {
        Entry::Procedure(name) => win.missing_gate("winmm.dll", name),
        Entry::Kernel(name) => win.api_gate(sake::win::api::Dll::Kernel32, name),
    }
}

/// 関数 `api` のために、名前 `name` のファイルを kernel32 に探させる。
///
/// # 契約
/// - 拒む: kernel32 の [`lookup::find`] の拒むもの
/// - 後: 完全な名前か、無い訳 @test(sake::guests mmioname::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &[u8]) -> Result<Result<Vec<u8>, WinError>, End>)]
pub fn find_file(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    lookup::find(&mut ctx.base(), api, name)
}

/// 関数 `api` の UTF-16 の名前の引数 `name` を、既定の ANSI のコードページのバイトにして読む。
///
/// # 契約
/// - 拒む: kernel32 の `read_name_units` の拒むもの。932 の [`ansi`] の拒む文字は `UnmeasuredAnsiName`
/// - 後: 似た文字への置き換えもするバイト (無い文字は `?`)。読めない名前は access violation の答え @test(sake::guests mmiowide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub fn read_wide_name(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let units = match read_name_units(&mut ctx.base(), api, name)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    let code_page = ctx.core().code_page;
    let bytes = match code_page {
        CodePage::Western => Some(units.units().iter().map(|unit| western_fit(*unit)).collect()),
        CodePage::Japanese => ansi(units.units(), code_page),
    };
    bytes.map(Ok).ok_or(unsupported(api, WinmmCase::UnmeasuredAnsiName))
}

/// 既定の ANSI のコードページのバイト `bytes` を UTF-16 の終わりの 0 まで書けるバイトにする。
///
/// # 契約
/// - 拒む: 932 で変換できない列なら `None`
/// - 後: 小さい端の単位と終わりの 0 @test(sake::guests mmiowide::the_default_host_matches_windows)
pub fn wide_text(ctx: &Ctx<'_, '_, Winmm>, bytes: &[u8]) -> Option<Vec<u8>> {
    let units = wide(bytes, ctx.view().core.code_page)?;
    Some(units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect())
}
