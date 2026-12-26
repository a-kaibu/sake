//! モジュールの一覧の写し (`Module32First`・`Module32Next` と W 版)。
//!
//! 写しは作ったときの一覧で、後から変わらない。並びは EnumProcessModules と同じで先頭は実行ファイル (guest/toolmod.golden)。
//! ANSI の `Module32Next` は th32ProcessID を書かない (実機は入れ物の値のまま)。

use sake_kernel32_core::process::Width;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::{SnapshotKey, filled, opened, step};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::codepage::wide;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::state;

/// モジュールの一覧の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "Module32First", module_first),
    api!(Kernel32, "Module32Next", module_next),
    api!(Kernel32, "Module32FirstW", module_first_wide),
    api!(Kernel32, "Module32NextW", module_next_wide),
];

/// MODULEENTRY32 の大きさ。
const ENTRY_LEN: u32 = 548;
/// MODULEENTRY32W の大きさ。
const WIDE_ENTRY_LEN: u32 = 1064;
/// szModule の長さ (終わりの 0 を含む)。
const NAME_LEN: usize = 256;
/// szExePath の長さ (終わりの 0 を含む)。
const PATH_LEN: usize = 260;
/// ANSI の項目の szExePath の位置 (dwSize の後から数える)。
const PATH_AT: u32 = 284;
/// th32ProcessID の位置 (dwSize の後から数える)。
const PROCESS_AT: usize = 4;

/// 一覧の一つのモジュール。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Loaded {
    /// 置いた基底。
    #[save(1)]
    base: u32,
    /// イメージの大きさ (見出しの SizeOfImage)。
    #[save(2)]
    size: u32,
    /// パス (ANSI、終わりの 0 を含めない)。
    #[save(3)]
    path: Vec<u8>,
    /// 参照の数。
    #[save(4)]
    usage: u32,
}

/// 基底 `base` のイメージの見出しの SizeOfImage。
fn image_size(ctx: &mut Ctx<'_, '_, Kernel32>, base: u32) -> Result<u32, End> {
    let word = |ctx: &mut Ctx<'_, '_, Kernel32>, at: u32| ctx.read_or_raise::<u32>(Va::new(at))?.map_err(|_| state("モジュールの見出しを読めない"));
    let header = word(ctx, base.wrapping_add(0x3C))?;
    word(ctx, base.wrapping_add(header).wrapping_add(0x50))
}

/// 今のモジュールの一覧。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::module_bases`] の拒むものと、パスを測っていないモジュールがあれば `Unsupported`
/// - 後: 読み込まれているモジュールごとの基底・大きさ・パス・数 @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ページを置く途中で止まる
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<Loaded>, End> {
    let mut modules = Vec::new();
    for base in needs::module_bases(ctx, api)? {
        let size = image_size(ctx, base)?;
        let (path, usage) = needs::module_entry(ctx, base).ok_or(unsupported(api, Kernel32Case::ModulePathUnmeasured))?;
        modules.push(Loaded { base, size, path: path.to_vec(), usage });
    }
    Ok(modules)
}

/// パス `path` のファイルの名前。
///
/// # 契約
/// - 後: 最後の `\` の後 (無ければ全て) @kani(toolhelp_file_name)
pub(super) fn file_name(path: &[u8]) -> &[u8] {
    let start = path.iter().rposition(|&byte| byte == b'\\').and_then(|at| at.checked_add(1));
    start.and_then(|start| path.get(start..)).absent(Absent::Omitted, path)
}

/// `units` を `length` 単位の欄に収め、残りを 0 で埋めた UTF-16 のバイト列。
///
/// # 契約
/// - 後: `length` の 2 倍のバイトで、終わりの単位は 0 @kani(toolhelp_units)
pub(super) fn filled_units(units: &[u16], length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = units.iter().take(length.saturating_sub(1)).flat_map(|unit| unit.to_le_bytes()).collect();
    bytes.resize(length.saturating_mul(2), 0);
    bytes
}

/// `text` を `length` バイトの欄に収まる長さに切り、終わりの 0 を足す。
fn terminated(text: &[u8], length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = text.iter().take(length.saturating_sub(1)).copied().collect();
    bytes.push(0);
    bytes
}

/// dwSize の後の、名前より前の欄: th32ModuleID は 1、番号、二つの数、基底、大きさ、ハンドル。
fn numbers(module: &Loaded, process: u32) -> Vec<u8> {
    crate::guest::le_bytes(&[1, process, module.usage, module.usage, module.base, module.size, module.base])
}

/// Module32First (`first`) と Module32Next の答え。
///
/// # 契約
/// - 拒む: 項目を読めないか書けなければ access violation。小さい dwSize と写しでないハンドルが重なれば `Unsupported`
/// - 後: 項目の dwSize が小さければ ANSI は ERROR_INVALID_PARAMETER・W は ERROR_BAD_LENGTH、写しでないハンドルは ERROR_INVALID_HANDLE、終わりなら ERROR_NO_MORE_FILES で、どれも FALSE。ANSI は終わりの 0 までの名前とパス (ANSI の Next は th32ProcessID を書かない)、W は欄の全てを書いて TRUE @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を進めた後で項目を書けない
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, entry: Va, first: bool, width: Width) -> Result<Reply, End> {
    let (least, short) = match width {
        Width::Ansi => (ENTRY_LEN, WinError::INVALID_PARAMETER),
        Width::Wide => (WIDE_ENTRY_LEN, WinError::BAD_LENGTH),
    };
    let key: SnapshotKey = match opened(ctx, api, handle, entry, least, short)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let snapshot = ctx.dll_mut().snapshots.open.get_mut(&key).ok_or(state("ハンドルの写しが無い"))?;
    let stepped = step(snapshot.modules.len(), snapshot.next_module, first);
    snapshot.next_module = stepped.next;
    let Some(module) = stepped.shown.and_then(|at| snapshot.modules.get(at)).cloned() else {
        return ctx.fail(WinError::NO_MORE_FILES, FALSE);
    };
    let process = ctx.core().pid;
    let mut bytes = numbers(&module, process);
    match width {
        Width::Wide => {
            let path = wide(&module.path, ctx.core().code_page).ok_or(state("ANSI のパスを UTF-16 にできない"))?;
            let name = wide(file_name(&module.path), ctx.core().code_page).ok_or(state("ANSI の名前を UTF-16 にできない"))?;
            bytes.extend(filled_units(&name, NAME_LEN));
            bytes.extend(filled_units(&path, PATH_LEN));
            filled(ctx, entry, &bytes)
        }
        Width::Ansi => {
            if !first {
                // Next は th32ProcessID を飛ばして、その前と後を書く。
                let after = bytes.split_off(PROCESS_AT.saturating_add(4));
                bytes.truncate(PROCESS_AT);
                if let Err(reply) = ctx.write_or_raise(Va::new(entry.get().wrapping_add(4)), &bytes)? {
                    return Ok(reply);
                }
                if let Err(reply) = ctx.write_or_raise(Va::new(entry.get().wrapping_add(12)), &after)? {
                    return Ok(reply);
                }
            } else if let Err(reply) = ctx.write_or_raise(Va::new(entry.get().wrapping_add(4)), &bytes)? {
                return Ok(reply);
            }
            if let Err(reply) = ctx.write_or_raise(Va::new(entry.get().wrapping_add(32)), &terminated(file_name(&module.path), NAME_LEN))? {
                return Ok(reply);
            }
            filled(ctx, Va::new(entry.get().wrapping_add(PATH_AT)), &terminated(&module.path, PATH_LEN))
        }
    }
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 写しの最初のモジュール ([`answer`])。位置を最初の後へ戻す @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn module_first(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Module32First", handle, entry, true, Width::Ansi)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 写しの次のモジュール ([`answer`]) @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn module_next(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Module32Next", handle, entry, false, Width::Ansi)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: [`module_first`] の MODULEENTRY32W の版 @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn module_first_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Module32FirstW", handle, entry, true, Width::Wide)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: [`module_next`] の MODULEENTRY32W の版 (番号も書く) @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn module_next_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Module32NextW", handle, entry, false, Width::Wide)
}
