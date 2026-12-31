//! 実行ファイルを起こす (shell32 の `ShellExecuteA`・`ShellExecuteW`・`ShellExecuteExA`・`ShellExecuteExW`)。
//!
//! Windows 実機で測った規則 (guest/shellrun.golden、guest/runas.golden、guest/shellmask.golden):
//! - 動詞は NULL・空・`open` (`Ex` は `runas` も)。名前は引用符で囲めて、拡張子が無ければ `.exe` を足す。
//! - 作業のディレクトリは、在るディレクトリなら lpDirectory (相対なら今のディレクトリから)、NULL・空・無い名前なら
//!   今のディレクトリ。子の現在のディレクトリもこれになる。
//! - `X:\` から書いた名前と区切りのある名前は作業のディレクトリから読む。区切りの無い名前は作業のディレクトリ、システムの
//!   ディレクトリ、`PATH` の順に探す (親の実行ファイルのディレクトリは探さない)。
//! - 子のコマンド行は `"完全な名前" 引数`。子の起動の情報は STARTF_USESHOWWINDOW と nShow の下位 16 ビット。
//! - 起こせれば `ShellExecute` は 42 と最後のエラー 0、`Ex` は TRUE と hInstApp 0x2A。hProcess は SEE_MASK_NOCLOSEPROCESS
//!   があれば子のハンドル、無ければ NULL。SEE_MASK_NOASYNC の無い SEE_MASK_ASYNCOK は最後のエラーが E_PENDING。
//! - 無いファイルは `ShellExecute` が 2、`Ex` は FALSE と hInstApp 2 と hProcess NULL で ERROR_FILE_NOT_FOUND。有る実行
//!   ファイルの登録の無い動詞は 31 と ERROR_NO_ASSOCIATION。
//! - `Ex` の cbSize が構造体の大きさでなければ、FALSE と hInstApp 5 と ERROR_ACCESS_DENIED で、hProcess は書かない。
//! - `Ex` の SEE_MASK_DOENVSUBST は lpFile と lpDirectory の `%名前%` を展開する (lpParameters はそのまま)。
//!
//! Windows が窓や関連付けのアプリを開く使い方 (.exe でない有るファイル、ディレクトリ、URL、SEE_MASK_FLAG_NO_UI の無い失敗、
//! open と runas でない登録のある動詞) は `Unsupported`。

use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::args::Number;
use sake_winapi::portable::ShellExecuteAt;
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::child::Answer;
use sake::win::kernel32::child::shell::{Answer as Written, MISSING_INSTANCE, UNASSOCIATED_INSTANCE, write_answer};
use sake::win::kernel32::child::Given;
use sake::win::kernel32::look::Kind;
use sake_kernel32::child::{Shown, shell_launch, system_dirs};
use sake::win::encoding::Encoding;
use sake_kernel32::folders::read_text;
use sake_kernel32::shellfile::{current, look, resolve_from};
use sake_shell32_core::execute::info::Mask;
use sake_shell32_core::execute::{Program, Reach, Verb, command_line, info, program_of, shown, verb_of};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// 実行ファイルを起こす関数。
pub static APIS: [Api; 4] = [
    api!(Shell32, "ShellExecuteA", portable shell_execute_a, loads Unmeasured),
    api!(Shell32, "ShellExecuteW", portable shell_execute_w, loads Unmeasured),
    api!(Shell32, "ShellExecuteExA", portable shell_execute_ex_a, loads Unmeasured),
    api!(Shell32, "ShellExecuteExW", portable shell_execute_ex_w, loads Unmeasured),
];

/// 引数の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_PARAMETERS: usize = 32_767;

/// 起こす指定 (番地は 0 が NULL)。
#[derive(Clone, Copy, Debug)]
struct Asked {
    answer: Answer,
    chars: Encoding,
    verb: u32,
    file: u32,
    parameters: u32,
    directory: u32,
    show: u32,
    /// lpFile と lpDirectory の `%名前%` を展開するか。
    expands: bool,
}

/// 起こそうとした結果。
enum Outcome {
    /// 実行ファイルを読んでいる (スレッドを止める答え)。
    Started(Reply),
    /// ファイルが無い。
    Missing,
    /// ファイルは在るが、動詞の登録が無い。
    Unassociated,
}

/// `ShellExecuteA(窓, 動詞, ファイル, 引数, ディレクトリ, 表示)`。
///
/// # 契約
/// - 拒む: [`execute`] の拒むものと、動詞 runas
/// - 後: 起こせば 0x2A と最後のエラー 0、無ければ 2 と ERROR_FILE_NOT_FOUND (guest/shellrun.golden) @test(sake::guests shellrun::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End>)]
fn shell_execute_a(ctx: &mut Ctx<'_, '_, Shell32>, (_window, verb, file, parameters, directory, show): (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End> {
    let asked = Asked { answer: Answer::Instance, chars: Encoding::Ansi, verb: verb.get(), file: file.get(), parameters: parameters.get(), directory: directory.get(), show: show.0, expands: false };
    instance(ctx, asked)
}

/// `ShellExecuteW`。`ShellExecuteA` と同じで、文字列は UTF-16。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End>)]
fn shell_execute_w(ctx: &mut Ctx<'_, '_, Shell32>, (_window, verb, file, parameters, directory, show): (Handle, Va, Va, Va, Va, Number)) -> Result<Reply, End> {
    let asked = Asked { answer: Answer::InstanceWide, chars: Encoding::Wide, verb: verb.get(), file: file.get(), parameters: parameters.get(), directory: directory.get(), show: show.0, expands: false };
    instance(ctx, asked)
}

/// `ShellExecute` の A 版と W 版の本体。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Asked) -> Result<Reply, End>)]
fn instance(ctx: &mut Ctx<'_, '_, Shell32>, asked: Asked) -> Result<Reply, End> {
    match execute(ctx, asked, false)? {
        Outcome::Started(reply) => Ok(reply),
        Outcome::Missing => ctx.fail(WinError::FILE_NOT_FOUND, MISSING_INSTANCE),
        Outcome::Unassociated => ctx.fail(WinError::NO_ASSOCIATION, UNASSOCIATED_INSTANCE),
    }
}

/// `ShellExecuteExA(SHELLEXECUTEINFOA)`。
///
/// # 契約
/// - 拒む: 読めない SHELLEXECUTEINFOA、測っていない旗 ([`info::read`])、SEE_MASK_FLAG_NO_UI の無い失敗、[`execute`] の拒むもの
/// - 後: 起こせば hInstApp 0x2A と hProcess を書いて TRUE (runas は管理者に上げた子)。起こせなければ hInstApp と hProcess を書いて FALSE
///   (guest/shellrun.golden、guest/runas.golden、guest/shellmask.golden) @test(sake::guests shellmask::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ShellExecuteAt,)) -> Result<Reply, End>)]
fn shell_execute_ex_a(ctx: &mut Ctx<'_, '_, Shell32>, (info,): (ShellExecuteAt,)) -> Result<Reply, End> {
    extended(ctx, info, Encoding::Ansi)
}

/// `ShellExecuteExW`。`ShellExecuteExA` と同じで、文字列は UTF-16。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ShellExecuteAt,)) -> Result<Reply, End>)]
fn shell_execute_ex_w(ctx: &mut Ctx<'_, '_, Shell32>, (info,): (ShellExecuteAt,)) -> Result<Reply, End> {
    extended(ctx, info, Encoding::Wide)
}

/// `ShellExecuteEx` の A 版と W 版の本体。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, ShellExecuteAt, Encoding) -> Result<Reply, End>)]
fn extended(ctx: &mut Ctx<'_, '_, Shell32>, info: ShellExecuteAt, chars: Encoding) -> Result<Reply, End> {
    let api = match chars {
        Encoding::Ansi => "ShellExecuteExA",
        Encoding::Wide => "ShellExecuteExW",
    };
    let word = info.width();
    let mut bytes = vec![0u8; sake_num::host_len(info::size(word))];
    abi::read_into(ctx.process(), ctx.env(), info.at(), &mut bytes).or_unsupported(api, Shell32Case::UnreadableExecuteInfo)?;
    let fields = match info::read(&bytes, word).ok_or(unsupported(api, Shell32Case::UnmeasuredExecute))? {
        info::Read::WrongSize => {
            write_answer(ctx.process(), ctx.env(), info, Written::Denied)?;
            return ctx.fail(WinError::ACCESS_DENIED, FALSE);
        }
        info::Read::Asked(fields) => fields,
    };
    let info::Info { mask, verb, file, parameters, directory, show } = fields;
    let given = Given { process: mask.keeps_process(), pending: mask.pending() };
    let answer = match chars {
        Encoding::Ansi => Answer::Shell(info, given),
        Encoding::Wide => Answer::ShellWide(info, given),
    };
    let asked = Asked { answer, chars, verb, file, parameters, directory, show, expands: mask.expands() };
    match execute(ctx, asked, true)? {
        Outcome::Started(reply) => Ok(reply),
        Outcome::Missing => refused(ctx, info, mask, (Written::Missing, WinError::FILE_NOT_FOUND)),
        Outcome::Unassociated => refused(ctx, info, mask, (Written::Unassociated, WinError::NO_ASSOCIATION)),
    }
}

/// 起こせなかった `ShellExecuteEx` の答え。
///
/// # 契約
/// - 拒む: SEE_MASK_FLAG_NO_UI が無ければ (Windows は知らせの窓を出す) `Unsupported`
/// - 後: `written` を書いて FALSE と最後のエラー `error`
#[flux_rs::spec(fn(&mut Ctx<Shell32>, ShellExecuteAt, Mask, (Written, WinError)) -> Result<Reply, End>)]
fn refused(ctx: &mut Ctx<'_, '_, Shell32>, info: ShellExecuteAt, mask: Mask, (written, error): (Written, WinError)) -> Result<Reply, End> {
    if !mask.quiet() {
        return Err(unsupported("ShellExecuteEx", Shell32Case::UnmeasuredExecuteDialog));
    }
    write_answer(ctx.process(), ctx.env(), info, written)?;
    ctx.fail(error, FALSE)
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
        Some(Verb::RunAs) if !raises => return Err(unsupported(api, Shell32Case::UnmeasuredVerb)),
        Some(verb) => verb,
        None => return Err(unsupported(api, Shell32Case::UnmeasuredVerb)),
    };
    let file = match text_of(ctx, api, asked.file, asked.chars)? {
        Ok(file) => expanded(ctx, api, file, asked.expands)?,
        Err(reply) => return Ok(Outcome::Started(reply)),
    };
    let program = file.as_deref().and_then(program_of).ok_or(unsupported(api, Shell32Case::UnmeasuredFile))?;
    let show = shown(asked.show);
    let directory = match text_of(ctx, api, asked.directory, asked.chars)? {
        Ok(directory) => {
            let directory = expanded(ctx, api, directory, asked.expands)?;
            working(ctx, api, directory.as_deref())?
        }
        Err(reply) => return Ok(Outcome::Started(reply)),
    };
    let Some(path) = found(ctx, api, &program, &directory)? else {
        return Ok(Outcome::Missing);
    };
    if verb == Verb::Unregistered {
        return Ok(Outcome::Unassociated);
    }
    let parameters = parameters_of(ctx, api, asked.parameters, asked.chars)?;
    let parts: Option<Vec<&str>> = path.parts().iter().map(sake::text::Wtf8::as_str).collect();
    let command = command_line(&parts.ok_or(unsupported(api, Shell32Case::UnmeasuredFile))?, &parameters);
    let given = Shown { elevated: verb == Verb::RunAs, directory, show };
    Ok(match shell_launch(&mut ctx.base(), &path, &command, asked.answer, given)? {
        Some(reply) => Outcome::Started(reply),
        None => Outcome::Missing,
    })
}

/// `expands` なら `text` の `%名前%` を展開する。
#[flux_rs::spec(fn(&Ctx<Shell32>, &str, Option<Vec<u16>>, bool) -> Result<Option<Vec<u16>>, End>)]
fn expanded(ctx: &Ctx<'_, '_, Shell32>, api: &'static str, text: Option<Vec<u16>>, expands: bool) -> Result<Option<Vec<u16>>, End> {
    match text {
        Some(units) if expands => ctx.expand_environment(&units).map(Some).map_err(|halt| ended(api, halt)),
        text => Ok(text),
    }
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
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Encoding) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
fn text_of(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: u32, chars: Encoding) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if at == 0 {
        return Ok(Ok(None));
    }
    Ok(read_text(&mut ctx.base(), api, at, chars)?.map(|text| Some(text.units().to_vec())))
}

/// 番地 `at` の引数 (NULL なら空)。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Encoding) -> Result<Vec<u16>, End>)]
fn parameters_of(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: u32, chars: Encoding) -> Result<Vec<u16>, End> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let too_long = unsupported(api, Shell32Case::UnreadableExecuteText);
    match chars {
        Encoding::Ansi => {
            let text = abi::read_name(ctx.process(), ctx.env(), Va::new(at), MAX_PARAMETERS, too_long).or_unsupported(api, Shell32Case::UnreadableExecuteText)?;
            let code_page = ctx.core().code_page;
            sake::win::kernel32::codepage::wide(&text, code_page).ok_or(unsupported(api, Shell32Case::UnreadableExecuteText))
        }
        Encoding::Wide => {
            let text = abi::read_wide(ctx.process(), ctx.env(), Va::new(at), MAX_PARAMETERS).or_unsupported(api, Shell32Case::UnreadableExecuteText)?;
            Ok(text.ok_or(too_long)?.units().to_vec())
        }
    }
}
