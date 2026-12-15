//! 資源 (user32 の `LoadImageA`・`LoadStringA`)。
//!
//! 資源のディレクトリ (.rsrc) の無いモジュール (実行ファイルかゲストの DLL) から読もうとすると、
//! Windows と同じく名前を見ずに NULL と ERROR_RESOURCE_DATA_NOT_FOUND を返す (guest/image.golden)。
//! 資源のディレクトリのあるモジュール、系の像 (hinst が NULL)、ファイルからの読み込みは止める。

use super::api::{Api, At, api, unsupported};
use super::state;
use super::error::WinError;
use super::codepage::ansi;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;
use crate::pe::Key;
use crate::run::CodePage;

/// 資源の像の関数。
pub static APIS: [Api; 2] = [
    api!("user32", "LoadImageA", load_image_a, 6),
    api!("user32", "LoadStringA", load_string_a, 4),
];

/// IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR の最大 (IMAGE_CURSOR)。
const IMAGE_LAST: u32 = 2;
/// ファイルから読む (LR_LOADFROMFILE)。
const LR_LOADFROMFILE: u32 = 0x0010;

impl Windows {
    /// モジュールのハンドル `hinst` (実行ファイルかゲストの DLL の基底) の資源のディレクトリ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 実行ファイルとゲストの DLL のどちらの基底でもなければ `None`
    /// - 後: そのモジュールの資源のディレクトリ (無ければ `Some(None)`) @test(sake::image image::the_default_host_matches_windows)
    pub(super) fn resources_of(&self, hinst: u32) -> Option<Option<&crate::pe::Resources>> {
        if hinst == self.image_base {
            return Some(self.image_resources.as_ref());
        }
        // 実機の kernel32 は資源のディレクトリを持つ (中身は測っていないので空) —
        // 無い種類は DATA ではなく TYPE_NOT_FOUND になる (membad プローブの frn.mod_k32 は 0x715)。
        if self.table_base("kernel32") == Some(hinst) {
            static EMPTY: crate::pe::Resources = crate::pe::Resources::empty();
            return Some(Some(&EMPTY));
        }
        self.modules.iter().find(|loaded| loaded.base == hinst).map(|loaded| loaded.resources.as_ref())
    }
}

/// モジュールの資源の像を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: hinst が NULL (系の像)、LR_LOADFROMFILE、IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類、資源のディレクトリのあるモジュール、どのモジュールでもないハンドルは `Unsupported`
/// - 後: 資源のディレクトリの無い実行ファイルとゲストの DLL は、名前に関わらず NULL と ERROR_RESOURCE_DATA_NOT_FOUND @test(sake::image image::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load_image_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hinst, _name, kind, _cx, _cy, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "LoadImageA";
    if hinst == 0 {
        return Err(unsupported(API, "hinst が NULL の系の像"));
    }
    if flags & LR_LOADFROMFILE != 0 {
        return Err(unsupported(API, "LR_LOADFROMFILE"));
    }
    if kind > IMAGE_LAST {
        return Err(unsupported(API, "IMAGE_BITMAP・IMAGE_ICON・IMAGE_CURSOR 以外の種類"));
    }
    let Some(resources) = win.resources_of(hinst) else {
        // 実機は実行ファイルでもゲストの DLL でもないハンドルを ERROR_RESOURCE_DATA_NOT_FOUND で 0 とする (membad プローブの ldcur.mod_one は 0x714)。
        return win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0);
    };
    if resources.is_some() {
        return Err(unsupported(API, "資源のディレクトリのあるモジュールの像"));
    }
    win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0)
}

/// 文字列の表の資源の種類 (RT_STRING)。
const RT_STRING: u16 = 6;
/// 文字列の表の一つの塊の文字列の数。
const BLOCK: u32 = 16;
/// 文字列の表の塊として読む大きさの上限 (16 個の、長さ 65535 の文字列)。
const BLOCK_LIMIT: u32 = 16 * (2 + 2 * 0xFFFF);

/// 文字列の資源を ANSI のバイトで読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 実行ファイルとゲストの DLL でないハンドル、資源のディレクトリか文字列の表の無いモジュール、複数の言語のある塊、壊れた塊、ANSI にできない文字、932 で ASCII でない文字列の切り詰め、負の長さ、長さ 0 で無い文字列、書けない受け取り先は `Unsupported`
/// - 後: hinst が NULL なら実行ファイル。番号の文字列 (塊の言語が一つならその言語) を ANSI にして、長さ - 1 バイトまでと 0 を書き、書いたバイト数 (0 を除く) を返す。長さ 0 は何も書かずに -1。塊の中の空きは 0 を書いて 0、塊が無ければ 0 を書いて 0 と ERROR_RESOURCE_NAME_NOT_FOUND。他は最後のエラーを変えない @test(sake::loadstr loadstr::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 文字列を書いた後で最後のエラーを書く途中で止まる
fn load_string_a(win: &mut Windows, env: &mut Env<'_>, at: At, [hinst, id, buffer, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "LoadStringA";
    let size = i32::from_ne_bytes(size.to_ne_bytes());
    let Ok(room) = u32::try_from(size) else {
        return Err(unsupported(API, "負の長さ"));
    };
    let module = if hinst == 0 { win.image_base } else { hinst };
    let Some(resources) = win.resources_of(module) else {
        // 実機は実行ファイルでもゲストの DLL でもないハンドルを ERROR_RESOURCE_DATA_NOT_FOUND で 0 とする (membad プローブの ldstr.mod_one は 0x714)。
        return win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0);
    };
    // 実機は資源のディレクトリの無いモジュールでも (membad プローブの nores.self)、
    // 資源があっても文字列の表が無ければ (loadstr.control — 版の情報だけの exe)、
    // 同じく graceful に「無い」とする — 0 を書いて 0 と ERROR_RESOURCE_TYPE_NOT_FOUND
    // (種類の検査が先 — FindResourceA と同じ順序)。
    let missing = resources.is_none_or(|resources| resources.all().all(|(kind, _, _)| *kind != Key::Id(RT_STRING)));
    if missing {
        if room != 0 {
            if let Err(reply) = crate::win::api::write_guest(win, env, at, buffer, &[0])? {
                return Ok(reply);
            }
        }
        return win.fail(env, at.thread, WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    let Some(resources) = resources else { return Err(state("文字列の表の有無")) };
    let block = u16::try_from(((id & 0xFFFF) / BLOCK).saturating_add(1)).map_err(|_| unsupported(API, "塊の番号"))?;
    let found = crate::win::user::rescursor::one_language(resources.languages(&Key::Id(RT_STRING), &Key::Id(block)), crate::win::nls::default_locale(win));
    let text = match found {
        Some(data) => block_string(win, env, module, data, id % BLOCK)?,
        None => None,
    };
    if room == 0 {
        return match text {
            Some(_) => Ok(Reply::Return(u32::MAX)),
            None => Err(unsupported(API, "長さ 0 で無い文字列")),
        };
    }
    let units = text.as_deref().unwrap_or_default();
    let bytes = ansi(units, win.code_page).ok_or(unsupported(API, "ANSI にできない文字"))?;
    let keep = usize::try_from(room.saturating_sub(1)).unwrap_or(usize::MAX).min(bytes.len());
    if keep < bytes.len() && win.code_page == CodePage::Japanese && !units.iter().all(|unit| *unit < 0x80) {
        return Err(unsupported(API, "932 で ASCII でない文字列の切り詰め"));
    }
    let mut written = bytes.get(..keep).unwrap_or_default().to_vec();
    written.push(0);
    // 実機は書けない受け取り先を access violation とする (membad プローブの loadstr.null/wild)。
    if let Err(reply) = crate::win::api::write_guest(win, env, at, buffer, &written)? {
        return Ok(reply);
    }
    let count = u32::try_from(keep).map_err(|_| unsupported(API, "4 GiB を超える文字列"))?;
    match found {
        None => win.fail(env, at.thread, WinError::RESOURCE_NAME_NOT_FOUND, 0),
        Some(_) => Ok(Reply::Return(count)),
    }
}

/// モジュール `module` の文字列の表の塊 `data` の `index` 番目の文字列 (空なら `None`)。
///
/// # 契約
/// - 前: `data` は `module` の資源の在りか @caller
/// - 拒む: 塊が大きすぎる、読めない、文字列がその番号まで続かなければ `Unsupported`
/// - 後: 16 個の (長さ、UTF-16) の並びの `index` 番目。長さ 0 なら `None` @test(sake::loadstr loadstr::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 塊を読んだ後で止まる (ゲストのメモリは読むだけ)
fn block_string(win: &Windows, env: &mut Env<'_>, module: u32, data: crate::pe::Data, index: u32) -> Result<Option<Vec<u16>>, End> {
    const API: &str = "LoadStringA";
    if data.size > BLOCK_LIMIT {
        return Err(unsupported(API, "大きすぎる文字列の表の塊"));
    }
    let mut bytes = vec![0u8; usize::try_from(data.size).unwrap_or(0)];
    let at = Va::new(module.wrapping_add(data.rva));
    if env.mem(win.process, |mem| mem.read(at, &mut bytes))?.is_err() {
        return Err(unsupported(API, "読めない文字列の表の塊"));
    }
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    let mut cursor = 0usize;
    for _ in 0..index {
        let len = usize::from(*units.get(cursor).ok_or(unsupported(API, "壊れた文字列の表の塊"))?);
        cursor = cursor.saturating_add(1).saturating_add(len);
    }
    let len = usize::from(*units.get(cursor).ok_or(unsupported(API, "壊れた文字列の表の塊"))?);
    if len == 0 {
        return Ok(None);
    }
    let start = cursor.saturating_add(1);
    let text = units.get(start..start.saturating_add(len)).ok_or(unsupported(API, "壊れた文字列の表の塊"))?;
    Ok(Some(text.to_vec()))
}

