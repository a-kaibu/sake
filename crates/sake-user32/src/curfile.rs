//! ファイルのカーソル (user32 の `LoadCursorFromFileA`)。
//!
//! Windows 実機 (guest/curfile.golden) で測った規則はそれぞれの関数の契約に書く。カーソルはファイル全体を読み終えてから
//! 作る ([`sake::win::leaf::Reads`])。読んだ後のファイルは要らない (体験版 a3fd は読んだ直後に消す)。

use sake::guest::Va;
use kome::IoOutcome;

use super::cursor::Cursor;
use super::needs::{cursor_path, read_cursor_file, whole_cursor_bytes};
use sake_user32_core::iconload::dib_shape;
use super::User;
use sake::win::encoding::Encoding;
use sake::end::End;
use sake_user32_core::le::{dword, word};
use sake::svc::files::FileKey;
use sake::win::api::{Dll, Api, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::surface::Depth;
use sake::win::kernel32::file::{Started, Unstarted};
use sake::win::{Answered, Pending, Reply, Whole, state};

/// ファイルのカーソルの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "LoadCursorFromFileA", load_cursor_from_file_a),
    row!(User32, "LoadCursorFromFileW", load_cursor_from_file_w),
];

/// 読み終えた後の答えで名乗る関数の名前。
const API: &str = "LoadCursorFromFileA";
/// .ico のファイルの種類 (ICONDIR の idType)。
const ICON_TYPE: u16 = 1;
/// .cur のファイルの種類 (ICONDIR の idType)。
const CURSOR_TYPE: u16 = 2;
/// 動くカーソル (.ani) のファイルの初めの 4 バイト。
const ANIMATED: &[u8] = b"RIFF";
/// アイコンの熱点 (32x32 の像の中央)。項目の熱点の欄は、アイコンでは面の数と画素のビットの数になる。
const ICON_HOT: (u16, u16) = (16, 16);
/// ICONDIR と一つの ICONDIRENTRY の大きさ。
const HEADERS: usize = 22;

/// .cur か .ico のファイルの中身の、一つだけの像の形。
///
/// # 契約
/// - 拒む: 動くカーソル、測っていない種類、一つでない像、[`dib_shape`] の拒む像なら扱わない使い方
/// - 後: 見出しか、項目の言う像の範囲に足りない中身と、初めの語が 0 でない中身は `None` (guest/curfile.golden の four・no_image・one_short・not_cursor)。
///   他は項目の熱点 (アイコンなら [`ICON_HOT`]) と、項目の位置と大きさの DIB の形 @test(sixteen_color_cursor_files_keep_their_pixels) @test(sake::guests curfile::the_default_host_matches_windows)
fn parse(file: &[u8]) -> Result<Option<Cursor>, User32Case> {
    if file.starts_with(ANIMATED) {
        return Err(User32Case::AnimatedCursorFile);
    }
    if file.len() < HEADERS || word(file, 0) != 0 {
        return Ok(None);
    }
    let hot = match word(file, 2) {
        CURSOR_TYPE => (word(file, 10), word(file, 12)),
        ICON_TYPE => ICON_HOT,
        _ => return Err(User32Case::AnimatedCursorFile),
    };
    if word(file, 4) != 1 {
        return Err(User32Case::CursorSetMultiImage);
    }
    match file.get(sake_user32_core::masks::Span { start: dword(file, 18), len: dword(file, 14) }.range()) {
        Some(dib) => {
            let colored = if word(dib, 14) == Depth::Indexed8.bits() { Depth::Indexed8 } else { Depth::Indexed4 };
            dib_shape(sake_geom::Point { x: hot.0, y: hot.1 }, dib, colored).map(Some)
        }
        None => Ok(None),
    }
}

/// `LoadCursorFromFileA(名前)`。
///
/// # 契約
/// - 後: ANSI の名前で [`load_cursor_from_file`] と同じ @test(sake::guests curfile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn load_cursor_from_file_a(ctx: &mut Ctx<'_, '_, User>, (name,): (Va,)) -> Result<Reply, End> {
    load_cursor_from_file(ctx, name, Encoding::Ansi)
}

/// `LoadCursorFromFileW(名前)`。
///
/// # 契約
/// - 後: UTF-16 の名前で [`load_cursor_from_file`] と同じ @test(sake::guests iconres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn load_cursor_from_file_w(ctx: &mut Ctx<'_, '_, User>, (name,): (Va,)) -> Result<Reply, End> {
    load_cursor_from_file(ctx, name, Encoding::Wide)
}

/// 名前のファイルからカーソルを読み始める。
///
/// # 契約
/// - 拒む: [`cursor_path`] の拒む名前、ディレクトリ・アクセスの拒否・4 GiB を超える・読み込みを出せないファイル (Windows で測っていない) なら `End`
/// - 後: 無いファイルと、途中の無い道筋は ERROR_FILE_NOT_FOUND、共有できないファイルは ERROR_SHARING_VIOLATION、空のファイルは ERROR_FILE_INVALID で NULL。あるファイルは読み込みを出してスレッドを止め、読み終えたら [`settled`] で答える。読めない名前は access violation の答え @test(sake::guests curfile::the_default_host_matches_windows) @test(sake::guests iconres::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Va, Encoding) -> Result<Reply, End>)]
fn load_cursor_from_file(ctx: &mut Ctx<'_, '_, User>, name: Va, chars: Encoding) -> Result<Reply, End> {
    let path = match cursor_path(ctx, API, name.get(), chars)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    match read_cursor_file(ctx, &path)? {
        Ok(Started::Missing) | Err(Unstarted::NoDirectory) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Started::Reading(io, file)) => Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::User32), answer: None })),
        Ok(Started::Empty) => ctx.fail(WinError::FILE_INVALID, 0),
        Err(Unstarted::Shared) => ctx.fail(WinError::SHARING_VIOLATION, 0),
        Err(Unstarted::Unopenable | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, User32Case::UnopenableCursorFile)),
    }
}

/// カーソルのファイルの読み込みが終端した。中身からカーソルを作り、ファイルを閉じて答えを返す。
///
/// # 契約
/// - 拒む: 表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、[`parse`] の拒む中身、尽きたハンドルは `Unsupported`
/// - 後: 新しいカーソルのハンドル。カーソルでない中身は NULL。どちらも最後のエラーは 0 @test(sake::guests curfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — カーソルを置いた後で止まる
/// - 順序: カーソルを置いてからファイルを閉じる
#[flux_rs::spec(fn(&mut Ctx<User>, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, User>, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいるカーソルのファイルが表に無い"))?;
    let Some(bytes) = whole_cursor_bytes(outcome, expected, data)? else { return Err(unsupported(API, User32Case::CursorFileReadFailed)) };
    let cursor = parse(bytes).map_err(|case| unsupported(API, case))?;
    let handle = match cursor {
        Some(cursor) => ctx.dll_mut().cursors.insert(cursor).ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?.0,
        None => 0,
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value: handle, error: WinError::SUCCESS })
}

#[cfg(test)]
mod tests;
