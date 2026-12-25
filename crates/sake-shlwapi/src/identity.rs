//! Windows の種類を答える関数 (序数 437 の `IsOS` と `DllGetVersion`)。
//!
//! 答えは日本語版 Windows 11 Home の実機 (guest/shlmisc.ja-golden)。sake の GetVersionEx も同じ機械の値を答える。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::ValueType;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::dllversion::{self, DllVersion};

use super::Shlwapi;

/// 種類を答える関数。
pub static APIS: [Api; 2] = [
    api!(Shlwapi, "DllGetVersion", dll_get_version),
    api!(Shlwapi, "IsOS", is_os),
];

/// shlwapi.dll の版 (808 の Windows 11)。
const VERSION: DllVersion = DllVersion { file: [10, 0, 0x295A, 0x2754], platform: 1 };

/// ERROR_IO_PENDING (種類 0x1C が、ドメインを問う RPC の後に残す)。
const ERROR_IO_PENDING: WinError = WinError::code::<997>();

/// 一度だけの準備をする種類を、既に問うたか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Asked {
    /// 種類 0x0E (OS_FASTUSERSWITCHING)。
    #[save(1)]
    switching: bool,
    /// 種類 0x1C (OS_DOMAINMEMBER)。
    #[save(2)]
    domain: bool,
}

/// 種類 `kind` の IsOS の答えと、変える最後のエラー (`asked` は前に問うた種類)。
///
/// # 契約
/// - 後: Windows 11 Home の 32 ビットのプロセスに当たる種類だけ真。種類 0x0E・0x1C は初めだけ、0x23 はいつも、最後のエラーを変える @kani(os_kinds) @test(sake::guests shlmisc_matches_japanese_windows)
///
/// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
const fn os_answer(kind: u32, asked: Asked) -> (bool, Option<WinError>) {
    let holds = matches!(kind, 0x01 | 0x03 | 0x04 | 0x07 | 0x12 | 0x13 | 0x14 | 0x19 | 0x1A | 0x1E | 0x25 | 0x28 | 0x29 | 0x2B);
    let error = match kind {
        0x0E if !asked.switching => Some(WinError::SUCCESS),
        0x1C if !asked.domain => Some(ERROR_IO_PENDING),
        0x23 => Some(WinError::FILE_NOT_FOUND),
        _ => None,
    };
    (holds, error)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`os_answer`] の真偽と最後のエラー。問うた種類を覚える @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ValueType,)) -> Result<Reply, End>)]
fn is_os(ctx: &mut Ctx<'_, '_, Shlwapi>, (kind,): (ValueType,)) -> Result<Reply, End> {
    let asked = &mut ctx.dll_mut().asked;
    let (holds, error) = os_answer(kind.0, *asked);
    asked.switching |= kind.0 == 0x0E;
    asked.domain |= kind.0 == 0x1C;
    let value = if holds { TRUE } else { FALSE };
    match error {
        Some(error) => ctx.fail(error, value),
        None => Ok(Reply::Return(value)),
    }
}

/// # 契約
/// - 拒む: [`dllversion::answer`] の拒むもの
/// - 後: 版 [`VERSION`] の [`dllversion::answer`] @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`dllversion::answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn dll_get_version(ctx: &mut Ctx<'_, '_, Shlwapi>, (info,): (Va,)) -> Result<Reply, End> {
    dllversion::answer(ctx, info, VERSION)
}
