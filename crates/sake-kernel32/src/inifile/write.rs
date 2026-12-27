//! 初期化ファイルへ書く関数: WritePrivateProfileStringA。
//!
//! Windows 実機 (CI の Windows、guest/profwrite.golden) で測った規則:
//! - 答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る (消すだけでも空のファイルができる)。三つとも NULL
//!   (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す。
//! - 書いたファイルは、どの行も CR LF で終わる (終わりの無かった最後の行にも付く)。
//! - 節と鍵の名前は前後の空白とタブを除き、ASCII の大文字と小文字を区別せず、重なれば最初の一つを扱う。値はそのまま書く。
//! - 鍵の値を替えると、`=` までと値の後の空白とタブは残り、`=` の後の空白と前の値が新しい値になる。
//! - 節の終わりは、次の節があれば、その前の最後の中身の行 (空行と `;` の行でない行) の後、無ければファイルの終わり。
//!   無い鍵は節の終わりに `鍵=値` を足し、無い節はファイルの終わりに `[節]` と足す。
//! - 値が NULL なら鍵の行だけを消し、鍵が NULL なら節の行から節の終わりまでを消す。無いものは消さない。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::{Pending, Reply, Whole};
use sake::win::leaf::called;
use sake::win::kernel32::inifile::{Ask, Query};
use crate::inifile::{read_label, read_text};
use sake::win::kernel32::inifile::write::{API, Stage, contents, put};

/// WritePrivateProfileStringA。
///
/// # 契約
/// - 拒む: 節が NULL で鍵か値がある呼び出し、書けば読み直せなくなる名前や値、読めないか開けないファイルは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の答え。ファイルが在って空でなければ読んでから書く @test(sake::guests profwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn write_private_profile_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, value, file): (Va, Va, Va, Va)) -> Result<Reply, End> {
    if section.get() == 0 && key.get() == 0 && value.get() == 0 {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
        return Ok(Reply::Return(0));
    }
    let Some(section) = read_label(ctx, API, section.get())? else { return Err(unsupported(API, Kernel32Case::ProfileNullSection)) };
    let key = read_label(ctx, API, key.get())?;
    let value = read_text(ctx, API, value.get())?;
    if section.contains(&0x5D) || key.as_ref().is_some_and(|key| key.contains(&0x3D) || matches!(key.first(), Some(0x3B | 0x5B))) || [Some(&section), key.as_ref(), value.as_ref()].into_iter().flatten().any(|text| text.iter().any(|unit| matches!(*unit, 0x0A | 0x0D))) {
        return Err(unsupported(API, Kernel32Case::ProfileUnwritableText));
    }
    let path = crate::inifile::file_path(ctx, API, file.get())?;
    let query = Query { api: called(crate::TABLES, API)?, ask: Ask::Write { section, key, value }, out: Va::new(0), code_page: ctx.core().code_page };
    let data: &[u8] = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().profile_reads.insert(io, query);
            ctx.dll_mut().profile_writes.insert(io, Stage::Write { path, data: Vec::new() });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Profile, answer: None }));
        }
        Ok(Started::Missing | Started::Empty) => &[],
        Err(Unstarted::NoDirectory | Unstarted::Unopenable) => return Err(unsupported(API, Kernel32Case::ProfileFileUnopenable)),
        Err(Unstarted::Shared) => return Err(unsupported(API, Kernel32Case::ProfileFileShared)),
        Err(Unstarted::TooLarge) => return Err(unsupported(API, Kernel32Case::ProfileFileTooLarge)),
        Err(Unstarted::NoResources) => return Err(unsupported(API, Kernel32Case::ProfileNoSystemResources)),
    };
    let data = contents(&query, data)?;
    put(ctx, &path, data)
}
