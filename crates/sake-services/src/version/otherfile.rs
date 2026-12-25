//! 実行ファイル自身でないファイルの版の情報: ファイルの全体を読み ([`sake::win::Whole::Leaf`])、
//! PE の資源から版の情報を取り出して答える。Windows 実機 (guest/verother.golden) で測った。

use sake::end::End;
use sake::pe;
use sake::win::api::unsupported;
use crate::version::cases::VersionCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::Finished;
use sake::win::{Answered, state};

use super::Version;
use super::fileversion::{RT_VERSION, answer, checked};

/// 空のファイルのエラー (empty.*)。
pub(super) const EMPTY: WinError = WinError::RESOURCE_DATA_NOT_FOUND;
/// PE でないファイルのエラー (text.*・mz.*)。
const NOT_IMAGE: WinError = WinError::RESOURCE_DATA_NOT_FOUND;
/// 資源の無い実行ファイルのエラー (bare.*)。
pub(super) const NO_RESOURCES: WinError = WinError::RESOURCE_TYPE_NOT_FOUND;

/// 読み込みが終端した。中身から版の情報を取り出して覚えた問い合わせに答え、ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、[`info_of`]・[`answer`] の拒むものは問い合わせた関数の `Unsupported`
/// - 後: [`info_of`] の中身での [`answer`] の答え @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 答えてからファイルを閉じる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Version>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Version>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let read = ctx.dll_mut().reads.remove(&io).ok_or(state("登録の無い版の情報の読み込み"))?;
    let api = read.api.name;
    let expected = ctx.core().files.length(file).ok_or(state("版の情報を読んでいるファイルが表に無い"))?;
    let Some(bytes) = sake::win::kernel32::file::whole_bytes(outcome, expected, data)? else { return Err(unsupported(api, VersionCase::UnopenableFile)) };
    let info = info_of(api, bytes)?;
    let answered = answer(ctx, api, info, read.query)?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(answered)
}

/// ファイルの中身 `file` の版の情報の資源。
///
/// # 契約
/// - 拒む: PE の印があるのに読めないファイル、版の情報の無いか一つでない資源、壊れた版の情報は `api` の `Unsupported`
/// - 後: 版の情報の資源の中身。PE の印の無いファイルと資源の無い PE はそのエラー @test(sake::guests verother::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn info_of(api: &'static str, file: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    if !signed(file) {
        return Ok(Err(NOT_IMAGE));
    }
    // DLL の印のあるファイルと無いファイルは別の入口で読む。
    let Ok(image) = pe::parse::<u32>(file).or_else(|_| pe::parse_dll(file)) else { return Err(unsupported(api, VersionCase::NotExecutable)) };
    let Some(resources) = image.resources else { return Ok(Err(NO_RESOURCES)) };
    let data = resources.only(RT_VERSION).ok_or(unsupported(api, VersionCase::NotOneLanguage))?;
    let from = sake::guest::host_len(data.rva);
    let bytes = image.contents.get(from..from.saturating_add(sake::guest::host_len(data.size))).ok_or(unsupported(api, VersionCase::UnreadableVersionInfo))?;
    checked(api, bytes.to_vec()).map(Ok)
}

/// PE の印 (先頭の "MZ" と、位置 0x3C の指す "PE\0\0") があるか。
fn signed(file: &[u8]) -> bool {
    if !file.starts_with(b"MZ") {
        return false;
    }
    let Some(at) = file.get(0x3C..0x40).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()) else { return false };
    let at = sake::guest::host_len(u32::from_le_bytes(at));
    file.get(at..at.saturating_add(4)) == Some(b"PE\0\0")
}
