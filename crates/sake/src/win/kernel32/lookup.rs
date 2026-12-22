//! 在るファイルを名前で探す (`SearchPathA` の既定の並び)。winmm の mmioOpen が使う。
//!
//! 並びは Windows 実機 (guest/mmioname.golden の search.*) で測った: 所を書いていない名前は、中にディレクトリを含んでも実行ファイルの
//! ディレクトリから順に探す。ドライブか区切りで始まる名前と、`.`・`..` で始まる名前は、現在のディレクトリからだけ。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::child::standard_dirs;
use super::look::kind_of;
use super::names::NamePage;
use super::path::{PathError, current_name, resolve_ending};

/// 名前 `name` が、探すディレクトリの並びを使わずに所を決めているか。
///
/// # 契約
/// - 後: ドライブを含むか、区切りで始まるか、始めの部分が `.` か `..` なら真 @test(placed_names_are_not_searched)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
fn placed(name: &[u8]) -> bool {
    let separator = |byte: &u8| *byte == b'\\' || *byte == b'/';
    let first = name.split(separator).next().unwrap_or_default();
    name.contains(&b':') || name.first().is_some_and(separator) || first == b"." || first == b".."
}

/// 関数 `api` のために、名前 `name` のファイルかディレクトリを探す。
///
/// # 契約
/// - 拒む: 扱わない名前か、記憶域の失敗なら `End`
/// - 後: 初めに在ったものの、ドライブからの完全な名前 (ANSI のバイト)。空の名前は ERROR_INVALID_PARAMETER、どこにも無ければ ERROR_FILE_NOT_FOUND @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探す途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (道筋を作るだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u8]) -> Result<Result<Vec<u8>, WinError>, End>)]
pub(in crate::win) fn find(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    if name.is_empty() {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    let code_page = ctx.core().code_page;
    let dirs = if placed(name) { vec![ctx.dll().current_dir.clone()] } else { standard_dirs(ctx, api)? };
    for dir in dirs {
        let (path, ending) = match resolve_ending(name, NamePage::ansi(code_page), &dir) {
            Ok(found) => found,
            Err(PathError::Guest(error)) => return Ok(Err(error)),
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        };
        if kind_of(ctx, &path, ending)?.is_ok() {
            return match current_name(&path, code_page) {
                Ok(found) => Ok(Ok(found)),
                Err(PathError::Guest(error)) => Ok(Err(error)),
                Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
            };
        }
    }
    Ok(Err(WinError::FILE_NOT_FOUND))
}

#[cfg(test)]
mod tests {
    use super::placed;

    #[test]
    fn placed_names_are_not_searched() {
        for name in [&b"C:\\a"[..], b"c:a", b"\\a", b"/a", b".\\a", b"..\\a", b"../a", b"."] {
            assert!(placed(name), "{name:?}");
        }
        for name in [&b"a"[..], b"a\\b", b".a", b"..a\\b", b""] {
            assert!(!placed(name), "{name:?}");
        }
    }
}
