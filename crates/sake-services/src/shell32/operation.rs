//! ファイルとディレクトリの操作 (shell32 の `SHFileOperationA`・`SHFileOperationW`)。旗の読み取り、元と行き先の
//! 組み合わせ、新しい名前は `sake-shell32-core` の `fileop`、ファイルを変えるのは kernel32 の `shellfile`。
//! 規則は guest/shfileop.golden。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::folders::Chars;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::{Flags, Function, layout};
use sake::win::portable::FileOpAt;
use sake::win::word::Word;

use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

mod run;
use run::{Run};

/// ファイルの操作の関数。
pub static APIS: [Api; 2] = [
    api!(Shell32, "SHFileOperationA", portable sh_file_operation_a),
    api!(Shell32, "SHFileOperationW", portable sh_file_operation_w),
];

/// 無いファイル (ERROR_FILE_NOT_FOUND)。
const MISSING: u32 = 0x02;
/// DE_SAMEFILE。
const SAME_FILE: u32 = 0x71;
/// DE_MANYSRC1DEST。
const MANY_SOURCES: u32 = 0x72;
/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 0x57;
/// ディレクトリでない名前を区切りで終えた行き先 (ERROR_DIRECTORY)。
const NOT_A_DIRECTORY: u32 = 0x10B;
/// ディレクトリを在るファイルへ写したとき (ERROR_INVALID_HANDLE)。
const DIRECTORY_ONTO_FILE: u32 = 0x06;
/// 別のディレクトリへ名前を変えるとき (DE_DIFFDIR)。
const OTHER_DIRECTORY: u32 = 0x73;
/// ディレクトリを在るファイルへ移すとき。
const MOVE_ONTO_FILE: u32 = 0x7E;
/// ディレクトリを自分の中へ写すか移すとき。
const INTO_ITSELF: u32 = 0x76;

/// `SHFileOperationA(操作)` (名前は既定の ANSI コードページ)。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`operate`] の答え @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (FileOpAt,)) -> Result<Reply, End>)]
fn sh_file_operation_a(ctx: &mut Ctx<'_, '_, Shell32>, (operation,): (FileOpAt,)) -> Result<Reply, End> {
    operate(ctx, "SHFileOperationA", operation, Chars::Ansi)
}

/// `SHFileOperationW(操作)` (名前は UTF-16)。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: [`operate`] の答え @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (FileOpAt,)) -> Result<Reply, End>)]
fn sh_file_operation_w(ctx: &mut Ctx<'_, '_, Shell32>, (operation,): (FileOpAt,)) -> Result<Reply, End> {
    operate(ctx, "SHFileOperationW", operation, Chars::Wide)
}

/// 構造体の `at` の 4 バイトの欄。
fn field(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes.get(at..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; 4]))
}

/// 構造体の `at` の番地の欄。4 GiB を超える番地は、読めない番地 (すべて 1) にする。
fn pointer(bytes: &[u8], at: usize, word: Word) -> u32 {
    match word {
        Word::Narrow => field(bytes, at),
        Word::Wide if field(bytes, at.saturating_add(4)) == 0 => field(bytes, at),
        Word::Wide => u32::MAX,
    }
}

/// 読んだ操作を行い、戻り値を返す。
///
/// # 契約
/// - 拒む: 読めないか書けない構造体、窓を出すか測っていない旗、測っていない形の元と行き先、断られた操作は `Unsupported`
/// - 後: 元の無い (NULL) 呼び出しと知らない機能は 0x57 で最後のエラーを変えない。他は aborted と mappings を 0 にし、
///   最後のエラーを 0 にして操作の番号を返す @test(sake::guests shfileop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, FileOpAt, Chars) -> Result<Reply, End>)]
fn operate(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, operation: FileOpAt, chars: Chars) -> Result<Reply, End> {
    let (word, layout) = (operation.width(), layout(operation.width()));
    let mut bytes = vec![0u8; layout.size];
    abi::read_into(ctx.process(), ctx.env(), operation.at(), &mut bytes).or_unsupported(api, Shell32Case::UnreadableFileOperation)?;
    let function = field(&bytes, layout.function);
    let [from, to] = [layout.from, layout.to].map(|at| pointer(&bytes, at, word));
    let [low, high, ..] = field(&bytes, layout.flags).to_le_bytes();
    let flags = u16::from_le_bytes([low, high]);
    if from == 0 {
        return Ok(Reply::Return(INVALID));
    }
    let at = |offset| Va::new(operation.at().get().wrapping_add(offset));
    let written = [at(layout.aborted), at(layout.mappings)];
    let Some(function) = Function::of(function) else {
        answer(ctx, api, written)?;
        return Ok(Reply::Return(INVALID));
    };
    let flags = Flags::of(flags).ok_or(unsupported(api, Shell32Case::FileOperationFlags))?;
    let from = match shellfile::read_list(&mut ctx.base(), api, from, chars)? {
        Ok(names) => names,
        Err(reply) => return Ok(reply),
    };
    let to = if function == Function::Delete {
        Vec::new()
    } else if to == 0 {
        return Err(unsupported(api, Shell32Case::FileOperationShape));
    } else {
        match shellfile::read_list(&mut ctx.base(), api, to, chars)? {
            Ok(names) => names,
            Err(reply) => return Ok(reply),
        }
    };
    let code = Run { api, flags }.run(ctx, function, &from, &to)?;
    answer(ctx, api, written)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(code))
}

/// fAnyOperationsAborted と hNameMappings に 0 を書く。
fn answer(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, [aborted, mappings]: [Va; 2]) -> Result<(), End> {
    let zeros: &[u8] = &[0; 4];
    for (at, bytes) in [(aborted, zeros), (mappings, zeros)] {
        if abi::write_bytes(ctx.process(), ctx.env(), at, bytes).or_fault()?.is_err() {
            return Err(unsupported(api, Shell32Case::UnwritableFileOperation));
        }
    }
    Ok(())
}
