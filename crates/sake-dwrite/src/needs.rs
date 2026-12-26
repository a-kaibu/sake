//! dwrite が他の DLL とプロセス全体に頼むこと。dwrite の処理の関数が自分の状態 ([`super::Dwrite`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_num::{Absent, OrAbsent as _};
use super::Dwrite;
use super::cases::DwriteCase;
use super::fonts::Look;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_gdi32::text::sysface::FontFile;

/// `handle` が画面の HMONITOR か (user32 の画面)。
///
/// # 契約
/// - 後: 画面の HMONITOR なら真 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
pub(super) const fn is_monitor(_: &Ctx<'_, '_, Dwrite>, handle: u32) -> bool {
    handle == sake_user32::monitors::PRIMARY
}

/// `key` (小文字、`-` の区切り) が Windows の地域の表にある名前か (kernel32 の EnumSystemLocalesEx の表)。
///
/// # 契約
/// - 後: 大文字と小文字、`-` と `_` を区別せずに、表の名前と同じなら真 @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (表と比べるだけ)
pub(super) fn is_installed_locale(key: &[u16]) -> bool {
    sake_kernel32_core::locale::names::is_listed(key)
}

/// 道筋 `path` の、機械のフォントのファイル (gdi32 のシステムのフォント)。
///
/// # 契約
/// - 拒む: 機械に無ければ `None`
/// - 後: 道筋の最後の名前が、大文字と小文字を区別せずに同じファイル @test(sake::guests dwface::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 道筋はどの並びでも (比べるだけ)
fn machine_file<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, path: &str) -> Option<&'a FontFile> {
    let name = path.rsplit('\\').next()?;
    ctx.under().system.iter().find(|file| file.machine.as_deref().is_some_and(|known| known.eq_ignore_ascii_case(name)))
}

/// 書体 `look` の機械のフォントのファイルと、その中の番号。機械に無ければ `None`。
///
/// # 契約
/// - 後: 書体の道筋のファイル @test(sake::guests dwfall::the_default_host_matches_windows)
pub(super) fn machine_face<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, look: Look) -> Option<(&'a FontFile, usize)> {
    Some((machine_file(ctx, look.row.path)?, sake::guest::host_len(look.row.index)))
}

/// 書体 `look` の、機械のフォントのファイルと、その中の面の番号。
///
/// # 契約
/// - 拒む: 機械に無いファイルの書体なら `api` の `End`
/// - 後: ファイルと面の番号 @test(sake::guests dwface::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 書体はどれでも (表を引くだけ)
pub(super) fn font_file<'a>(ctx: &'a Ctx<'_, '_, Dwrite>, api: &'static str, look: Look) -> Result<(&'a FontFile, usize), End> {
    machine_face(ctx, look).ok_or(unsupported(api, DwriteCase::AbsentFontFile))
}

/// 道筋 `path` の書体のファイルの書き込みの時刻 (FILETIME)。
///
/// # 契約
/// - 後: 機械のフォントのファイルなら、書体の head の表の変更の時刻。無いか読めなければ 0 @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 道筋はどの並びでも (比べるだけ)
pub(super) fn font_time(ctx: &Ctx<'_, '_, Dwrite>, path: &str) -> u64 {
    machine_file(ctx, path).and_then(FontFile::modified).absent_default(Absent::NotFound)
}
