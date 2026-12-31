//! 名前からファイルと、ゲストの文字列・塊の入れ物を用意する。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::search_paths;
use sake::win::error::WinError;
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
/// - 拒む: kernel32 の [`search_paths::find`] の拒むもの
/// - 後: 完全な名前か、無い訳 @test(sake::guests mmioname::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, &[u8]) -> Result<Result<Vec<u8>, WinError>, End>)]
pub fn find_file(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    search_paths::find(search_paths::search_paths(&mut ctx.base()), name).map_err(|halt| sake::win::step::ended(api, halt))
}
