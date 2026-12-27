//! 道筋からファイルの見せる名前を取る `GetFileTitle` (A と W)。
//!
//! 測った決まり (guest/filetitle.h):
//! - 名前は最後の `\` の後ろで、`/` は他の字と同じ。終わりの `\` 一つは落とす。
//! - `\` で終わらない相対の道筋では、終わりの `.` を落とす (`*` のすぐ後の `.` は残す)。根のドライブからの道筋では残す。
//! - ショートカットなどの [`HIDDEN`] の拡張子は、名前の初めでなければ見せない。他の拡張子は見せる (808 の設定)。
//! - 名前と終わりの 0 が大きさに収まれば書いて 0、収まらなければ要る大きさを返して何も書かない。NULL か空の道筋は -10。
//! - 答えのある道筋は最後のエラーを 0 にし、NULL の道筋は変えない。空の道筋は、プロセスで初めの (NULL でない道筋の) 呼び出しだけが 0 にする。

use sake::end::End;
use sake_comdlg32_core::title::{Refusal, shown_name};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use crate::comdlg32::cases::Comdlg32Case;
use crate::comdlg32::Comdlg32;
use sake::win::ctx::Ctx;
use sake::win::encoding::Encoding;
use sake::win::companions::Deed;
use sake::win::error::WinError;
use sake::win::kernel32::codepage::cp932::Invalid;
use sake_kernel32::codepage::{Length, read_bytes, read_units};
use sake::win::kernel32::codepage::{ansi, widen};

/// 道筋の見せる名前の関数。
pub static APIS: [Api; 2] = [
    api!(Comdlg32, "GetFileTitleA", get_file_title_a),
    api!(Comdlg32, "GetFileTitleW", get_file_title_w),
];

/// NULL か空の道筋の答え (負の値を 32 ビットにした -10)。
const NO_PATH: u32 = 10u32.wrapping_neg();
/// 名前の範囲を決めない道筋の、止める使い方。
const fn case(refusal: Refusal) -> Comdlg32Case {
    match refusal {
        Refusal::LongPath => Comdlg32Case::LongPath,
        Refusal::OtherPathForm => Comdlg32Case::OtherPathForm,
    }
}

/// 道筋 `path` の見せる名前と、名前が道筋の終わりまで続くか。
///
/// # 契約
/// - 拒む: [`shown_name`] の拒む道筋は `Unsupported`
/// - 後: [`shown_name`] の答え @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
fn name_of(api: &'static str, path: &[u16]) -> Result<(Vec<u16>, bool), End> {
    shown_name(path).map(|shown| (shown.name, shown.whole)).map_err(|refusal| unsupported(api, case(refusal)))
}

/// GetFileTitle の本体。
///
/// # 契約
/// - 拒む: [`title_parts`] の拒む道筋、読めない道筋、書けない出力先、A の足りない大きさで、名前の後ろを除いた道筋かバイトの長さと単位の数の違う名前は `Unsupported`。kome の失敗は `End`
/// - 後: NULL の道筋は最後のエラーを変えずに -10、空の道筋は -10 (プロセスで初めの呼び出しだけが最後のエラーを 0 にする)。他は最後のエラーを 0 にし、名前 (`encoding` の単位) と終わりの 0 が `size` に収まれば書いて 0、収まらなければ要る大きさを返して何も書かない。NULL の出力先は、A は収まれば何も書かずに 0、W は要る大きさ @test(sake::guests filetitle::the_default_host_matches_windows) @test(sake::guests filetitlew::the_default_host_matches_windows) @test(sake::guests filetitle_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, &str, Encoding, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn file_title(ctx: &mut Ctx<'_, '_, Comdlg32>, api: &'static str, encoding: Encoding, (file, title, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    if file.get() == 0 {
        return Ok(Reply::Return(NO_PATH));
    }
    let code_page = ctx.core().code_page;
    let read = match encoding {
        Encoding::Ansi => read_bytes(ctx.process(), ctx.env(), file.get(), Length::Terminated)?.and_then(|bytes| widen(&bytes, code_page, Invalid::Replace)),
        Encoding::Wide => read_units(ctx.process(), ctx.env(), file.get(), Length::Terminated)?,
    };
    let Some(mut path) = read else { return Err(unsupported(api, Comdlg32Case::UnreadablePath)) };
    path.pop();
    let first = ctx.dll_mut().begin();
    if path.is_empty() {
        return if first { ctx.fail(WinError::SUCCESS, NO_PATH) } else { Ok(Reply::Return(NO_PATH)) };
    }
    ctx.mark(Deed::FileTitle);
    let (name, whole) = name_of(api, &path)?;
    let name = name.as_slice();
    // 大きさの引数は WORD。
    let [low, high, _, _] = size.0.to_le_bytes();
    let size = usize::from(u16::from_le_bytes([low, high]));
    let (len, mut bytes) = match encoding {
        Encoding::Ansi => {
            let Some(bytes) = ansi(name, code_page) else { return Err(unsupported(api, Comdlg32Case::UnreadablePath)) };
            if (bytes.len() != name.len() || !whole) && size <= bytes.len() {
                return Err(unsupported(api, Comdlg32Case::ShortAnsiTitle));
            }
            (bytes.len(), bytes)
        }
        Encoding::Wide => (name.len(), name.iter().flat_map(|unit| unit.to_le_bytes()).collect()),
    };
    if size <= len || (title.get() == 0 && encoding == Encoding::Wide) {
        let whole = u32::try_from(len.saturating_add(1)).map_err(|_| unsupported(api, Comdlg32Case::LongPath))?;
        return ctx.fail(WinError::SUCCESS, whole);
    }
    if title.get() != 0 {
        bytes.extend_from_slice(encoding.terminator());
        abi::write_bytes(ctx.process(), ctx.env(), title, &bytes).or_unsupported(api, Comdlg32Case::UnwritableTitle)?;
    }
    ctx.fail(WinError::SUCCESS, 0)
}

/// # 契約
/// - 拒む: [`file_title`] の拒むもの
/// - 後: 既定の ANSI コードページの [`file_title`] @test(sake::guests filetitle::the_default_host_matches_windows) @test(sake::guests filetitle_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_file_title_a(ctx: &mut Ctx<'_, '_, Comdlg32>, args: (Va, Va, DataLength)) -> Result<Reply, End> {
    file_title(ctx, "GetFileTitleA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`file_title`] の拒むもの
/// - 後: UTF-16 の [`file_title`] @test(sake::guests filetitlew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_file_title_w(ctx: &mut Ctx<'_, '_, Comdlg32>, args: (Va, Va, DataLength)) -> Result<Reply, End> {
    file_title(ctx, "GetFileTitleW", Encoding::Wide, args)
}
