//! 実行ファイルを起こす (shell32 の `ShellExecuteA`・`ShellExecuteW`・`ShellExecuteExA`・`ShellExecuteExW`)。
//!
//! Windows 実機で測った規則 (guest/shellrun.golden、guest/runas.golden):
//! - 動詞は NULL か `open` (`Ex` は `runas` も)。名前は引用符で囲めて、拡張子が無ければ `.exe` を足す。
//! - 作業のディレクトリは、在るディレクトリなら lpDirectory (相対なら今のディレクトリから)、NULL・空・無い名前なら
//!   今のディレクトリ。子の現在のディレクトリもこれになる。
//! - `X:\` から書いた名前と区切りのある名前は作業のディレクトリから読む。区切りの無い名前は作業のディレクトリ、システムの
//!   ディレクトリ、`PATH` の順に探す (親の実行ファイルのディレクトリは探さない)。
//! - 子のコマンド行は `"完全な名前" 引数`。子の起動の情報は STARTF_USESHOWWINDOW と nShow。
//! - 起こせれば `ShellExecute` は 42 と最後のエラー 0、`Ex` は TRUE、hInstApp 0x2A と子のハンドル。無ければ
//!   `ShellExecute` は 2、`Ex` は FALSE、hInstApp 2 と hProcess NULL で、どちらも ERROR_FILE_NOT_FOUND。
//!
//! 測っていない形 (他の fMask・クラス・ITEMIDLIST・他の動詞・`.exe` でない有るファイル・URL) は `Unsupported`。

#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::args::Number;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::child::Answer;
use sake::win::kernel32::child::shell::{Answer as Written, MISSING_INSTANCE, write_answer};
use sake::win::kernel32::look::Kind;
use sake_kernel32::child::{Shown, shell_launch, system_dirs};
use sake_kernel32::folders::{Chars, read_text};
use sake_kernel32::shellfile::{current, look, resolve_from};
use sake_shell32_core::execute::{Program, Reach, Verb, command_line, program_of, shown, verb_of};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// 実行ファイルを起こす関数。
pub static APIS: [Api; 4] = [
    api!(Shell32, "ShellExecuteA", shell_execute_a, loads Unmeasured),
    api!(Shell32, "ShellExecuteW", shell_execute_w, loads Unmeasured),
    api!(Shell32, "ShellExecuteExA", shell_execute_ex_a, loads Unmeasured),
    api!(Shell32, "ShellExecuteExW", shell_execute_ex_w, loads Unmeasured),
];

/// SHELLEXECUTEINFOA・W の大きさ (cbSize の値)。
const INFO_SIZE: u32 = 60;
/// SHELLEXECUTEINFO の 4 バイトの欄の数。
const FIELDS: usize = 15;
/// 測った fMask。
const MEASURED_MASK: u32 = 0x0080_0540;
/// 引数の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_PARAMETERS: usize = 32_767;

/// 起こす指定 (番地は 0 が NULL)。
#[derive(Clone, Copy, Debug)]
struct Asked {
    answer: Answer,
    chars: Chars,
    verb: u32,
    file: u32,
    parameters: u32,
    directory: u32,
    show: u32,
}

/// 起こそうとした結果。
enum Outcome {
    /// 実行ファイルを読んでいる (スレッドを止める答え)。
    Started(Reply),
    /// ファイルが無い。
    Missing,
}

/// 測った SHELLEXECUTEINFO の形か: cbSize 60、fMask 0x800540、lpIDList・lpClass・hkeyClass・dwHotKey・hIcon と hInstApp が 0
/// (hwnd は起こせるかに関わらず、hProcess は出力なので見ない)。
///
/// # 契約
/// - 後: 欄 0・1・8 から 13 が上の値なら真 @kani(shell_execute_shape)
pub(crate) const fn measured_shape(fields: &[u32; FIELDS]) -> bool {
    fields[0] == INFO_SIZE && fields[1] == MEASURED_MASK && fields[8] == 0 && fields[9] == 0 && fields[10] == 0 && fields[11] == 0 && fields[12] == 0 && fields[13] == 0
}

/// `ShellExecuteA(窓, 動詞, ファイル, 引数, ディレクトリ, 表示)`。
///
/// # 契約
/// - 拒む: [`execute`] の拒むものと、動詞 runas
/// - 後: 起こせば 0x2A と最後のエラー 0、無ければ 2 と ERROR_FILE_NOT_FOUND (guest/shellrun.golden) @test(sake::guests shellrun::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End>)]
fn shell_execute_a(ctx: &mut Ctx<'_, '_, Shell32>, (_window, verb, file, parameters, directory, show): (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End> {
    let asked = Asked { answer: Answer::Instance, chars: Chars::Ansi, verb: verb.get(), file: file.get(), parameters: parameters.get(), directory: directory.get(), show: show.0 };
    instance(ctx, asked)
}

/// `ShellExecuteW`。`ShellExecuteA` と同じで、文字列は UTF-16。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End>)]
fn shell_execute_w(ctx: &mut Ctx<'_, '_, Shell32>, (_window, verb, file, parameters, directory, show): (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End> {
    let asked = Asked { answer: Answer::InstanceWide, chars: Chars::Wide, verb: verb.get(), file: file.get(), parameters: parameters.get(), directory: directory.get(), show: show.0 };
    instance(ctx, asked)
}

/// `ShellExecute` の A 版と W 版の本体。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Asked) -> Result<Reply, End>)]
fn instance(ctx: &mut Ctx<'_, '_, Shell32>, asked: Asked) -> Result<Reply, End> {
    match execute(ctx, asked, false)? {
        Outcome::Started(reply) => Ok(reply),
        Outcome::Missing => ctx.fail(WinError::FILE_NOT_FOUND, MISSING_INSTANCE),
    }
}

/// `ShellExecuteExA(SHELLEXECUTEINFOA)`。
///
/// # 契約
/// - 拒む: 読めない SHELLEXECUTEINFOA、測っていない形 ([`measured_shape`])、[`execute`] の拒むもの
/// - 後: 起こせば hInstApp 0x2A と hProcess を書いて TRUE と最後のエラー 0 (runas は管理者に上げた子)。無ければ hInstApp 2 と
///   hProcess NULL を書いて FALSE と ERROR_FILE_NOT_FOUND (guest/shellrun.golden、guest/runas.golden) @test(sake::guests runas::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn shell_execute_ex_a(ctx: &mut Ctx<'_, '_, Shell32>, (info,): (Va,)) -> Result<Reply, End> {
    extended(ctx, info, Answer::Shell(info), Chars::Ansi)
}

/// `ShellExecuteExW`。`ShellExecuteExA` と同じで、文字列は UTF-16。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn shell_execute_ex_w(ctx: &mut Ctx<'_, '_, Shell32>, (info,): (Va,)) -> Result<Reply, End> {
    extended(ctx, info, Answer::ShellWide(info), Chars::Wide)
}

/// `ShellExecuteEx` の A 版と W 版の本体。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, Answer, Chars) -> Result<Reply, End>)]
fn extended(ctx: &mut Ctx<'_, '_, Shell32>, info: Va, answer: Answer, chars: Chars) -> Result<Reply, End> {
    let api = answer.api();
    let mut bytes = [0u8; 60];
    abi::read_into(ctx.process(), ctx.env(), info, &mut bytes).or_unsupported(api, Shell32Case::UnreadableExecuteInfo)?;
    let mut fields = [0u32; FIELDS];
    let (words, _) = bytes.as_chunks::<4>();
    for (field, &word) in fields.iter_mut().zip(words) {
        *field = u32::from_le_bytes(word);
    }
    if !measured_shape(&fields) {
        return Err(unsupported(api, Shell32Case::UnmeasuredExecute));
    }
    let [_, _, _, verb, file, parameters, directory, show, ..] = fields;
    match execute(ctx, Asked { answer, chars, verb, file, parameters, directory, show }, true)? {
        Outcome::Started(reply) => Ok(reply),
        Outcome::Missing => {
            let process = ctx.process();
            write_answer(process, ctx.env(), info, Written::Missing)?;
            ctx.fail(WinError::FILE_NOT_FOUND, FALSE)
        }
    }
}

/// 指定 `asked` を読み、実行ファイルを探して起こす。`raises` は runas を受けるか。
///
/// # 契約
/// - 拒む: NULL のファイル、読めない文字列、測っていない動詞・名前・表示の指定、有るが `.exe` でないファイルは `Unsupported`
/// - 後: 見つかれば起こして [`Outcome::Started`]、無ければ [`Outcome::Missing`]
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Asked, bool) -> Result<Outcome, End>)]
fn execute(ctx: &mut Ctx<'_, '_, Shell32>, asked: Asked, raises: bool) -> Result<Outcome, End> {
    let api = asked.answer.api();
    let verb_text = match text_of(ctx, api, asked.verb, asked.chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(Outcome::Started(reply)),
    };
    let verb = match verb_of(verb_text.as_deref()) {
        Some(Verb::Default) => Verb::Default,
        Some(Verb::RunAs) if raises => Verb::RunAs,
        Some(Verb::RunAs) | None => return Err(unsupported(api, Shell32Case::UnmeasuredVerb)),
    };
    let file = match text_of(ctx, api, asked.file, asked.chars)? {
        Ok(file) => file,
        Err(reply) => return Ok(Outcome::Started(reply)),
    };
    let program = file.as_deref().and_then(program_of).ok_or(unsupported(api, Shell32Case::UnmeasuredFile))?;
    let show = shown(asked.show).ok_or(unsupported(api, Shell32Case::UnmeasuredExecute))?;
    let directory = match text_of(ctx, api, asked.directory, asked.chars)? {
        Ok(directory) => working(ctx, api, directory.as_deref())?,
        Err(reply) => return Ok(Outcome::Started(reply)),
    };
    let Some(path) = found(ctx, api, &program, &directory)? else {
        return Ok(Outcome::Missing);
    };
    let parameters = parameters_of(ctx, api, asked.parameters, asked.chars)?;
    let parts: Option<Vec<&str>> = path.parts().iter().map(sake::text::Wtf8::as_str).collect();
    let command = command_line(&parts.ok_or(unsupported(api, Shell32Case::UnmeasuredFile))?, &parameters);
    let given = Shown { elevated: verb == Verb::RunAs, directory, show };
    Ok(match shell_launch(&mut ctx.base(), &path, &command, asked.answer, given)? {
        Some(reply) => Outcome::Started(reply),
        None => Outcome::Missing,
    })
}

/// 作業のディレクトリ: `directory` が在るディレクトリならそれ、他は今のディレクトリ。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Option<&[u16]>) -> Result<HostPath, End>)]
fn working(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, directory: Option<&[u16]>) -> Result<HostPath, End> {
    let now = current(&ctx.base());
    let Some(directory) = directory.filter(|text| !text.is_empty()) else {
        return Ok(now);
    };
    let path = resolve_from(api, directory, &now)?;
    Ok(if look(&mut ctx.base(), &path)? == Some(Kind::Directory) { path } else { now })
}

/// `program` の指す、在るファイル。
///
/// # 契約
/// - 拒む: ディレクトリ、`.exe` でないファイル、拡張子の無い名前そのもののファイルは `Unsupported`
/// - 後: 作業のディレクトリ (区切りの無い名前は続けてシステムのディレクトリと `PATH`) で最初に在るファイル。無ければ `None`
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &Program, &HostPath) -> Result<Option<HostPath>, End>)]
fn found(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, program: &Program, directory: &HostPath) -> Result<Option<HostPath>, End> {
    let mut places = vec![directory.clone()];
    if program.reach == Reach::Bare {
        places.extend(system_dirs(&ctx.base(), api)?);
    }
    for place in &places {
        if let Some(name) = &program.extensionless {
            let path = resolve_from(api, name, place)?;
            if look(&mut ctx.base(), &path)? == Some(Kind::File) {
                return Err(unsupported(api, Shell32Case::UnmeasuredFile));
            }
        }
        let path = resolve_from(api, &program.name, place)?;
        match look(&mut ctx.base(), &path)? {
            None => {}
            Some(Kind::File) if program.executable => return Ok(Some(path)),
            Some(Kind::File | Kind::Directory) => return Err(unsupported(api, Shell32Case::UnmeasuredFile)),
        }
    }
    Ok(None)
}

/// 番地 `at` の文字列 (MAX_PATH まで)。NULL なら `None`、読めなければ access violation の答え。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Chars) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
fn text_of(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: u32, chars: Chars) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if at == 0 {
        return Ok(Ok(None));
    }
    Ok(read_text(&mut ctx.base(), api, at, chars)?.map(|text| Some(text.units().to_vec())))
}

/// 番地 `at` の引数 (NULL なら空)。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Chars) -> Result<Vec<u16>, End>)]
fn parameters_of(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: u32, chars: Chars) -> Result<Vec<u16>, End> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let too_long = unsupported(api, Shell32Case::UnreadableExecuteText);
    match chars {
        Chars::Ansi => {
            let text = abi::read_name(ctx.process(), ctx.env(), Va::new(at), MAX_PARAMETERS, too_long).or_unsupported(api, Shell32Case::UnreadableExecuteText)?;
            let code_page = ctx.core().code_page;
            sake::win::kernel32::codepage::wide(&text, code_page).ok_or(unsupported(api, Shell32Case::UnreadableExecuteText))
        }
        Chars::Wide => {
            let text = abi::read_wide(ctx.process(), ctx.env(), Va::new(at), MAX_PARAMETERS).or_unsupported(api, Shell32Case::UnreadableExecuteText)?;
            Ok(text.ok_or(too_long)?.units().to_vec())
        }
    }
}
