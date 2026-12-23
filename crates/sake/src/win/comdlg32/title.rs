//! 道筋からファイルの見せる名前を取る `GetFileTitle` (A と W)。
//!
//! 測った決まり (guest/filetitle.h):
//! - 名前は最後の `\` の後ろで、`/` は他の字と同じ。終わりの `\` 一つは落とす。
//! - `\` で終わらない相対の道筋では、終わりの `.` を落とす (`*` のすぐ後の `.` は残す)。根のドライブからの道筋では残す。
//! - ショートカットなどの [`HIDDEN`] の拡張子は、名前の初めでなければ見せない。他の拡張子は見せる (808 の設定)。
//! - 名前と終わりの 0 が大きさに収まれば書いて 0、収まらなければ要る大きさを返して何も書かない。NULL か空の道筋は -10。
//! - 答えのある道筋は最後のエラーを 0 にし、NULL の道筋は変えない。空の道筋は、プロセスで初めの (NULL でない道筋の) 呼び出しだけが 0 にする。

#[cfg(kani)]
mod proofs;

use core::ops::Range;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Comdlg32Case;
use crate::win::comdlg32::Comdlg32;
use crate::win::ctx::Ctx;
use crate::win::encoding::Encoding;
use crate::win::companions::Deed;
use crate::win::error::WinError;
use crate::win::kernel32::codepage::cp932::Invalid;
use crate::win::kernel32::codepage::{Length, ansi, read_bytes, read_units, widen};

/// 道筋の見せる名前の関数。
pub static APIS: [Api; 2] = [
    api!(Comdlg32, "GetFileTitleA", get_file_title_a),
    api!(Comdlg32, "GetFileTitleW", get_file_title_w),
];

/// NULL か空の道筋の答え (負の値を 32 ビットにした -10)。
const NO_PATH: u32 = 10u32.wrapping_neg();
/// 測った相対の道筋の長さの上限。
const LONGEST_RELATIVE: usize = 256;
/// 測った、根のドライブからの道筋の長さの上限 (MAX_PATH から終わりの 0 を除く)。
const LONGEST_ROOTED: usize = 259;
/// `\`。
const BACKSLASH: u16 = 0x5C;
/// `:`。
const COLON: u16 = 0x3A;
/// `.`。
const DOT: u16 = 0x2E;
/// `*`。
const STAR: u16 = 0x2A;
/// 見せない拡張子 (808 の HKEY_CLASSES_ROOT で NeverShowExt を持つ種類の拡張子の全て、小文字)。
const HIDDEN: [&[u8]; 14] = [
    b".accountpicture-ms", b".appref-ms", b".desklink", b".library-ms", b".lnk", b".mapimail", b".mydocs", b".pif", b".scf", b".search-ms", b".searchconnector-ms", b".url",
    b".website", b".zfsendtotarget",
];

/// 道筋 `path` の `i` 番目の単位 (終わりの後ろは 0)。
///
/// # 契約
/// - 後: 列の中ならその単位、外なら 0 @kani(file_title_parts)
///
/// 篩型で絞らない: 位置はどの値でも (列の外は 0)
#[flux_rs::spec(fn(&[u16], usize) -> u16)]
fn unit_at(path: &[u16], i: usize) -> u16 {
    path.get(i).copied().unwrap_or(0)
}

/// 道筋の最後の部分の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Parts {
    /// 名前の始まり。
    from: usize,
    /// 拡張子の `.` (無ければ `from`)。
    dot: usize,
    /// 名前の終わり。
    end: usize,
}

impl Parts {
    /// 道筋 `path` の見せる名前の範囲。
    ///
    /// # 契約
    /// - 後: 名前の初めでない [`HIDDEN`] の拡張子を除いた名前 @test(sake::guests filetitlew::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (列の外は空)
    #[flux_rs::spec(fn(Self, &[u16]) -> _)]
    fn shown(self, path: &[u16]) -> Range<usize> {
        let extension = path.get(self.dot..self.end).unwrap_or_default();
        self.from..if self.dot > self.from && hidden(extension) { self.dot } else { self.end }
    }
}

/// 道筋 `path` の最後の部分の名前の、始まりと、拡張子の `.` (無ければ始まり) と、終わり。
///
/// # 契約
/// - 拒む: `X:\` からでも相対でもない道筋、空か `.` だけの部分か他の `:` のある道筋は `OtherPathForm`、長さの上限を越えれば
///   `LongPath`
/// - 後: 最後の `\` の後ろ (終わりの `\` 一つは除く)。`\` で終わらない相対の道筋は、`*` のすぐ後でない終わりの `.` を除く。拡張子は名前の最後の `.` から @kani(file_title_parts) @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> Result<_, Comdlg32Case>)]
fn title_parts(path: &[u16]) -> Result<Parts, Comdlg32Case> {
    let letter = u8::try_from(unit_at(path, 0)).is_ok_and(|byte| byte.is_ascii_alphabetic());
    let rooted = letter && unit_at(path, 1) == COLON && unit_at(path, 2) == BACKSLASH;
    if path.len() > if rooted { LONGEST_ROOTED } else { LONGEST_RELATIVE } {
        return Err(Comdlg32Case::LongPath);
    }
    let mut from = if rooted { 3 } else { 0 };
    let mut end = path.len();
    // 今の部分に `.` でない単位があるか。
    let mut named = false;
    let mut i = from;
    while i < path.len() {
        match unit_at(path, i) {
            COLON => return Err(Comdlg32Case::OtherPathForm),
            BACKSLASH => {
                if !named {
                    return Err(Comdlg32Case::OtherPathForm);
                }
                if i.saturating_add(1) == path.len() {
                    end = i;
                } else {
                    from = i.saturating_add(1);
                    named = false;
                }
            }
            DOT => {}
            _ => named = true,
        }
        i = i.saturating_add(1);
    }
    if !named {
        return Err(Comdlg32Case::OtherPathForm);
    }
    if !rooted && end == path.len() {
        while end > from && unit_at(path, end.saturating_sub(1)) == DOT && !(end >= 2 && unit_at(path, end.saturating_sub(2)) == STAR) {
            end = end.saturating_sub(1);
        }
    }
    let mut dot = end;
    while dot > from {
        dot = dot.saturating_sub(1);
        if unit_at(path, dot) == DOT {
            break;
        }
    }
    Ok(Parts { from, dot, end })
}

/// 拡張子 `extension` (`.` から) が [`HIDDEN`] のどれか (大小はどちらでも) か。
///
/// # 契約
/// - 後: 表のどれかと、ASCII の大小の他は同じなら真 @kani(file_title_hidden) @test(sake::guests filetitlew::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn hidden(extension: &[u16]) -> bool {
    HIDDEN.iter().any(|known| known.len() == extension.len() && known.iter().zip(extension).all(|(&known, &unit)| u8::try_from(unit).is_ok_and(|byte| byte.to_ascii_lowercase() == known)))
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
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, &str, Encoding, (u32, u32, u32)) -> Result<Reply, End>)]
fn file_title(ctx: &mut Ctx<'_, '_, Comdlg32>, api: &'static str, encoding: Encoding, (file, title, size): (u32, u32, u32)) -> Result<Reply, End> {
    if file == 0 {
        return Ok(Reply::Return(NO_PATH));
    }
    let code_page = ctx.core().code_page;
    let read = match encoding {
        Encoding::Ansi => read_bytes(ctx.process(), ctx.env(), file, Length::Terminated)?.and_then(|bytes| widen(&bytes, code_page, Invalid::Replace)),
        Encoding::Wide => read_units(ctx.process(), ctx.env(), file, Length::Terminated)?,
    };
    let Some(mut path) = read else { return Err(unsupported(api, Comdlg32Case::UnreadablePath)) };
    path.pop();
    let first = ctx.dll_mut().begin();
    if path.is_empty() {
        return if first { ctx.fail(WinError::SUCCESS, NO_PATH) } else { Ok(Reply::Return(NO_PATH)) };
    }
    ctx.parts().1.deeds.mark(Deed::FileTitle);
    let span = title_parts(&path).map_err(|case| unsupported(api, case))?.shown(&path);
    let name_end = span.end;
    let name = path.get(span).unwrap_or_default();
    // 大きさの引数は WORD。
    let [low, high, _, _] = size.to_le_bytes();
    let size = usize::from(u16::from_le_bytes([low, high]));
    let (len, mut bytes) = match encoding {
        Encoding::Ansi => {
            let Some(bytes) = ansi(name, code_page) else { return Err(unsupported(api, Comdlg32Case::UnreadablePath)) };
            if (bytes.len() != name.len() || name_end != path.len()) && size <= bytes.len() {
                return Err(unsupported(api, Comdlg32Case::ShortAnsiTitle));
            }
            (bytes.len(), bytes)
        }
        Encoding::Wide => (name.len(), name.iter().flat_map(|unit| unit.to_le_bytes()).collect()),
    };
    if size <= len || (title == 0 && encoding == Encoding::Wide) {
        let whole = u32::try_from(len.saturating_add(1)).map_err(|_| unsupported(api, Comdlg32Case::LongPath))?;
        return ctx.fail(WinError::SUCCESS, whole);
    }
    if title != 0 {
        bytes.extend_from_slice(encoding.terminator());
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(title), &bytes).or_unsupported(api, Comdlg32Case::UnwritableTitle)?;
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
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_file_title_a(ctx: &mut Ctx<'_, '_, Comdlg32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    file_title(ctx, "GetFileTitleA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`file_title`] の拒むもの
/// - 後: UTF-16 の [`file_title`] @test(sake::guests filetitlew::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comdlg32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_file_title_w(ctx: &mut Ctx<'_, '_, Comdlg32>, args: (u32, u32, u32)) -> Result<Reply, End> {
    file_title(ctx, "GetFileTitleW", Encoding::Wide, args)
}
