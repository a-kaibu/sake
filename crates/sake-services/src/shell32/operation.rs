//! ファイルとディレクトリの操作 (shell32 の `SHFileOperationA`・`SHFileOperationW`)。旗の読み取り、元と行き先の
//! 組み合わせ、新しい名前は `sake-shell32-core` の `fileop`、ファイルを変えるのは kernel32 の `shellfile`。
//! 規則は guest/shfileop.golden と guest/shfileop2.golden。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::folders::Chars;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::layout::{field, layout, pointer};
use sake_shell32_core::fileop::{Flags, Function, Question};
use sake::win::portable::FileOpAt;

use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

mod change;
mod mappings;
mod rename;
mod run;
mod transfer;
use run::{Run, Stop};

/// ファイルの操作の関数。
pub static APIS: [Api; 3] = [
    api!(Shell32, "SHFileOperationA", portable sh_file_operation_a),
    api!(Shell32, "SHFileOperationW", portable sh_file_operation_w),
    api!(Shell32, "SHFreeNameMappings", portable mappings::sh_free_name_mappings),
];

/// 無いファイル (ERROR_FILE_NOT_FOUND)。
const MISSING: u32 = 0x02;
/// DE_SAMEFILE。
const SAME_FILE: u32 = 0x71;
/// DE_MANYSRC1DEST。
const MANY_SOURCES: u32 = 0x72;
/// DE_DIFFDIR (別のディレクトリへ名前を変える)。
const OTHER_DIRECTORY: u32 = 0x73;
/// DE_DESTSUBTREE (ディレクトリを自分の中へ写すか移す)。
const INTO_ITSELF: u32 = 0x76;
/// DE_DESTSAMETREE (ディレクトリを在る場所へ写すか移す)。
const SAME_DIRECTORY: u32 = 0x7D;
/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 0x57;
/// 名前に使えない文字 (ERROR_INVALID_NAME)。ワイルドカードの行き先。
const INVALID_NAME: u32 = 0x7B;
/// ディレクトリでない名前を区切りで終えた行き先 (ERROR_DIRECTORY)。
const NOT_A_DIRECTORY: u32 = 0x10B;
/// ディレクトリを在るファイルへ写したとき (ERROR_INVALID_HANDLE)。
const DIRECTORY_ONTO_FILE: u32 = 0x06;
/// ディレクトリを在るファイルへ移すとき。
const MOVE_ONTO_FILE: u32 = 0x7E;
/// 名前を避ける旗で、ディレクトリを自分の中へ移すとき。
const MOVE_INTO_ITSELF: u32 = 0x85;
/// 写しの先を開いたハンドルが塞いでいるとき (DE_INVALIDFILES)。
const HELD_TARGET: u32 = 0x7C;
/// 移す先の置き換えるファイルを開いたハンドルが塞いでいるとき (DE_ACCESSDENIEDSRC)。
const HELD_REPLACED: u32 = 0x78;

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

/// 読んだ操作を行い、戻り値を返す。
///
/// # 契約
/// - 拒む: 読めないか書けない構造体、窓を出して尋ねるか知らせる場面の操作、開いているファイルの衝突でない断られた操作は `Unsupported`
/// - 後: 元の無い (NULL) 呼び出しと知らない機能は 0x57 で最後のエラーを変えない。他は aborted を 0 にし、
///   mappings を避けて作った名前の対応表か 0 にし、最後のエラーを 0 にして操作の番号を返す
///   @test(sake::guests shfileop2::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで操作して止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, FileOpAt, Chars) -> Result<Reply, End>)]
fn operate(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, operation: FileOpAt, chars: Chars) -> Result<Reply, End> {
    let (word, layout) = (operation.width(), layout(operation.width()));
    let mut bytes = vec![0u8; layout.size];
    abi::read_into(ctx.process(), ctx.env(), operation.at(), &mut bytes).or_unsupported(api, Shell32Case::UnreadableFileOperation)?;
    let function = field(&bytes, layout.function);
    let [from, to] = [layout.from, layout.to].map(|at| pointer(&bytes, at, word));
    let [low, high, ..] = field(&bytes, layout.flags).to_le_bytes();
    if from == 0 {
        return Ok(Reply::Return(INVALID));
    }
    let written = layout.written(operation.at().get()).map(Va::new);
    let Some(function) = Function::of(function) else {
        mappings::answer(ctx, api, written, word, 0)?;
        return Ok(Reply::Return(INVALID));
    };
    let mut run = Run::new(api, Flags::of(u16::from_le_bytes([low, high])));
    let from = match shellfile::read_list(&mut ctx.base(), api, from, chars)? {
        Ok(names) => names,
        Err(reply) => return Ok(reply),
    };
    let to = if function == Function::Delete || to == 0 {
        None
    } else {
        match shellfile::read_list(&mut ctx.base(), api, to, chars)? {
            Ok(names) => Some(names),
            Err(reply) => return Ok(reply),
        }
    };
    let code = match run.run(ctx, function, &from, to) {
        Ok(code) | Err(Stop::Refused(code)) => code,
        Err(Stop::End(end)) => return Err(end),
    };
    let table = if code == 0 {
        run.mappings(ctx, word)?
    } else {
        run.ask(Question::Failure)?;
        0
    };
    mappings::answer(ctx, api, written, word, table)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(code))
}
