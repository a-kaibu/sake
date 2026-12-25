//! 実行ファイルを起こす (shell32 の `ShellExecuteExA`)。
//!
//! Windows 実機 (808、guest/runas.golden) で測った規則。SHELLEXECUTEINFOA は cbSize 60、fMask 0x800540
//! (SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOZONECHECKS)、hwnd NULL、lpDirectory NULL、
//! nShow 1 (体験版 c02c の Inno Setup の形):
//! - 動詞 NULL で実行ファイルを起こすと TRUE、最後のエラー 0、hInstApp 0x2A、hProcess に子のプロセスのハンドル。子の
//!   コマンド行は `"ファイル" 引数` (引用符つきの名前、空白一つ、引数)、今のディレクトリは親のものを受け継ぐ。
//! - 動詞 runas は UAC の確認を出し、「はい」なら管理者に上げた子を起こす (sake は確認を「はい」とする)。
//! - 無いファイルの runas は確認を出さずに FALSE、最後のエラー ERROR_FILE_NOT_FOUND、hInstApp 2 (SE_ERR_FNF)、hProcess NULL。
//!
//! 測っていない形 (他の fMask・ウィンドウ・ディレクトリ・nShow・クラス・ITEMIDLIST・他の動詞・ドライブから書かない名前・
//! `.exe` でない名前・有るファイルの引数の無い呼び出し・動詞 NULL の無いファイル) は `Unsupported`。

#[cfg(kani)]
mod proofs;

use kome::ProcessId;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::shell32::Shell32;
use crate::win::Reply;

/// 実行ファイルを起こす関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "ShellExecuteExA", shell_execute_ex_a, loads Unmeasured),
];

/// SHELLEXECUTEINFOA の大きさ (cbSize の値)。
const INFO_SIZE: u32 = 60;
/// SHELLEXECUTEINFOA の 4 バイトの欄の数。
const FIELDS: usize = 15;
/// 測った fMask。
const MEASURED_MASK: u32 = 0x0080_0540;
/// 測った nShow (SW_SHOWNORMAL)。
const SHOW_NORMAL: u32 = 1;
/// hInstApp の欄の位置。
const INSTANCE_AT: u32 = 32;
/// hProcess の欄の位置。
const PROCESS_AT: u32 = 56;
/// 起こせたときの hInstApp (guest/runas.golden の plain.instance)。
const STARTED_INSTANCE: u32 = 0x2A;
/// 無いファイルの hInstApp (SE_ERR_FNF、guest/runas.golden の missing.instance)。
const MISSING_INSTANCE: u32 = 2;
/// 名前と引数の長さの上限 (MAX_PATH ではなくコマンド行の 32767 文字に合わせる)。
const MAX_TEXT: usize = 32_767;
/// 管理者に上げる動詞。
const RUNAS: &[u8] = b"runas";
/// 起こせる名前の終わり (大文字小文字を区別しない)。
const EXE: &[u8] = b".exe";

/// 読んだ SHELLEXECUTEINFOA の動詞。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Verb {
    /// 動詞 NULL (既定の動作、管理者に上げない)。
    Default,
    /// 動詞 runas (管理者に上げる)。
    RunAs,
}

/// 起こすのを頼んだ結果として SHELLEXECUTEINFOA に書く答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Answer {
    /// 起こした (hInstApp 0x2A、hProcess はこのハンドル)。
    Started(u32),
    /// ファイルが無い (hInstApp 2、hProcess NULL)。
    Missing,
}

/// 測った SHELLEXECUTEINFOA の形か: cbSize 60、fMask 0x800540、hwnd・lpDirectory が NULL、nShow 1、hInstApp・lpIDList・
/// lpClass・hkeyClass・dwHotKey・hIcon が 0 (hProcess は出力なので見ない)。
///
/// # 契約
/// - 後: 欄 0・1・2・6・7・8 から 13 が上の値なら真 @kani(shell_execute_shape)
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u32; _]) -> bool)]
pub(in crate::win) const fn measured_shape(fields: &[u32; FIELDS]) -> bool {
    fields[0] == INFO_SIZE
        && fields[1] == MEASURED_MASK
        && fields[2] == 0
        && fields[6] == 0
        && fields[7] == SHOW_NORMAL
        && fields[8] == 0
        && fields[9] == 0
        && fields[10] == 0
        && fields[11] == 0
        && fields[12] == 0
        && fields[13] == 0
}

/// 動詞のバイト `verb` (NULL なら `None`) を読み分ける。
///
/// # 契約
/// - 拒む: NULL でも `runas` でもなければ `None` @kani(shell_execute_verb)
/// - 後: NULL は [`Verb::Default`]、ちょうど `runas` は [`Verb::RunAs`] @kani(shell_execute_verb)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(Option<&[u8]>) -> Option<Verb>)]
pub(in crate::win) const fn verb_of(verb: Option<&[u8]>) -> Option<Verb> {
    match verb {
        None => Some(Verb::Default),
        Some(RUNAS) => Some(Verb::RunAs),
        Some(_) => None,
    }
}

/// 測った名前の形か: ドライブと `\` で始まり (`X:\`)、`.exe` (大文字小文字を区別しない) で終わる。
///
/// # 契約
/// - 後: 長さが 7 以上で、0 番目が英字、1 番目が `:`、2 番目が `\`、最後の 4 バイトが大文字小文字を区別せず `.exe` なら真 @kani(shell_execute_file)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(in crate::win) fn measured_file(file: &[u8]) -> bool {
    let [drive, b':', b'\\', ..] = file else {
        return false;
    };
    let Some(tail) = file.len().checked_sub(EXE.len()).and_then(|start| file.get(start..)) else {
        return false;
    };
    file.len() > EXE.len().saturating_add(2) && drive.is_ascii_alphabetic() && tail.eq_ignore_ascii_case(EXE)
}

/// 子のコマンド行: 引用符つきの名前、空白一つ、引数 (guest/runas.golden の child.quoted・child.tail)。
///
/// # 契約
/// - 後: `"` + `file` + `"` + ` ` + `parameters` @kani(shell_execute_command)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> Vec<u8>)]
pub(in crate::win) fn command_line(file: &[u8], parameters: &[u8]) -> Vec<u8> {
    let mut line = Vec::with_capacity(file.len().saturating_add(parameters.len()).saturating_add(3));
    line.push(b'"');
    line.extend_from_slice(file);
    line.extend_from_slice(b"\" ");
    line.extend_from_slice(parameters);
    line
}

/// 答え `answer` の hInstApp と hProcess の値。
///
/// # 契約
/// - 後: [`Answer::Started`] は 0x2A とそのハンドル、[`Answer::Missing`] は 2 と 0 @kani(shell_execute_answer)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Answer) -> (u32, u32))]
pub(in crate::win) const fn answer_fields(answer: Answer) -> (u32, u32) {
    match answer {
        Answer::Started(handle) => (STARTED_INSTANCE, handle),
        Answer::Missing => (MISSING_INSTANCE, 0),
    }
}

/// SHELLEXECUTEINFOA `info` に答え `answer` の hInstApp と hProcess を書く。
///
/// # 契約
/// - 拒む: 書けなければ (呼び出しのときは読めた) `ShellExecuteExA` の `Unsupported`。kome の失敗は `End`
/// - 後: [`answer_fields`] の二つを hInstApp (32) と hProcess (56) へ書く (guest/runas.golden の *.instance・*.process) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, Answer) -> Result<(), End>)]
pub(in crate::win) fn write_answer(process: ProcessId, env: &mut Env<'_>, info: Va, answer: Answer) -> Result<(), End> {
    const API: &str = "ShellExecuteExA";
    let (instance, handle) = answer_fields(answer);
    abi::write_bytes(process, env, info.wrapping_add(INSTANCE_AT), &instance.to_le_bytes()).or_unsupported(API, Shell32Case::UnwritableExecuteInfo)?;
    abi::write_bytes(process, env, info.wrapping_add(PROCESS_AT), &handle.to_le_bytes()).or_unsupported(API, Shell32Case::UnwritableExecuteInfo)
}

/// `ShellExecuteExA(SHELLEXECUTEINFOA)`。
///
/// # 契約
/// - 拒む: 読めない SHELLEXECUTEINFOA か文字列、測っていない形 ([`measured_shape`]・[`verb_of`]・[`measured_file`])、有るファイルの NULL の引数、
///   動詞 NULL の無いファイル (どれも測っていない) は `Unsupported`。[`crate::win::kernel32::child::shell_launch`] の拒むもの
/// - 後: 有るファイルは読み込みを出してスレッドを止め、読み終えたら子を起こして hInstApp 0x2A・hProcess を書き TRUE と最後の
///   エラー 0 (runas は管理者に上げた子)。無いファイルの runas は hInstApp 2・hProcess NULL を書いて FALSE と
///   ERROR_FILE_NOT_FOUND (guest/runas.golden) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32,)) -> Result<Reply, End>)]
fn shell_execute_ex_a(ctx: &mut Ctx<'_, '_, Shell32>, (info,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ShellExecuteExA";
    let mut bytes = [0u8; 60];
    abi::read_into(ctx.process(), ctx.env(), Va::new(info), &mut bytes).or_unsupported(API, Shell32Case::UnreadableExecuteInfo)?;
    let mut fields = [0u32; FIELDS];
    let (words, _) = bytes.as_chunks::<4>();
    for (field, &word) in fields.iter_mut().zip(words) {
        *field = u32::from_le_bytes(word);
    }
    if !measured_shape(&fields) {
        return Err(unsupported(API, Shell32Case::UnmeasuredExecute));
    }
    let [_, _, _, verb_at, file_at, parameters_at, ..] = fields;
    let verb_text = if verb_at == 0 { None } else { Some(read_text(ctx, verb_at)?) };
    let verb = verb_of(verb_text.as_deref()).ok_or(unsupported(API, Shell32Case::UnmeasuredVerb))?;
    if file_at == 0 {
        return Err(unsupported(API, Shell32Case::UnmeasuredFile));
    }
    let file = read_text(ctx, file_at)?;
    if !measured_file(&file) {
        return Err(unsupported(API, Shell32Case::UnmeasuredFile));
    }
    // 引数の無い呼び出しは、無いファイル (guest/runas.golden の missing) だけを測った。
    let command = if parameters_at == 0 { None } else { Some(command_line(&file, &read_text(ctx, parameters_at)?)) };
    if let Some(reply) = super::needs::launch(ctx, &file, command.as_deref(), Va::new(info), verb == Verb::RunAs)? {
        return Ok(reply);
    }
    if verb == Verb::Default {
        return Err(unsupported(API, Shell32Case::MissingWithoutVerb));
    }
    let process = ctx.process();
    write_answer(process, ctx.env(), Va::new(info), Answer::Missing)?;
    ctx.fail(WinError::FILE_NOT_FOUND, FALSE)
}

/// ゲストの 0 で終わる文字列を読む。
///
/// # 契約
/// - 拒む: 読めないか 32767 バイトを超えれば `ShellExecuteExA` の `Unsupported`
/// - 後: 終わりの 0 を除いたバイト
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, u32) -> Result<Vec<u8>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Shell32>, at: u32) -> Result<Vec<u8>, End> {
    const API: &str = "ShellExecuteExA";
    let too_long = unsupported(API, Shell32Case::UnreadableExecuteText);
    abi::read_name(ctx.process(), ctx.env(), Va::new(at), MAX_TEXT, too_long).or_unsupported(API, Shell32Case::UnreadableExecuteText)
}
