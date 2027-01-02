//! 実行ファイルを起こす関数 (`ShellExecuteA`・`ShellExecuteW`・`ShellExecuteExA`・`ShellExecuteExW`) の処理。
//!
//! 指定を読み、実行ファイルを探して、起こす頼み ([`Launch`]) にする。Windows 実機で測った規則 (guest/shellrun.golden、
//! guest/runas.golden、guest/shellmask.golden):
//! - 動詞は NULL・空・`open` (`Ex` は `runas` も)。名前は引用符で囲めて、拡張子が無ければ `.exe` を足す。
//! - 作業のディレクトリは、在るディレクトリなら lpDirectory (相対なら今のディレクトリから)、NULL・空・無い名前なら
//!   今のディレクトリ。子の現在のディレクトリもこれになる。
//! - 子のコマンド行は `"完全な名前" 引数`。子の起動の情報は STARTF_USESHOWWINDOW と nShow の下位 16 ビット。
//! - 起こせれば `ShellExecute` は 42 と最後のエラー 0、`Ex` は TRUE と hInstApp 0x2A。hProcess は SEE_MASK_NOCLOSEPROCESS
//!   があれば子のハンドル、無ければ NULL。SEE_MASK_NOASYNC の無い SEE_MASK_ASYNCOK は最後のエラーが E_PENDING。
//! - 無いファイルは `ShellExecute` が 2、`Ex` は FALSE と hInstApp 2 と hProcess NULL で ERROR_FILE_NOT_FOUND。有る実行
//!   ファイルの登録の無い動詞は 31 と ERROR_NO_ASSOCIATION。
//! - `Ex` の cbSize が構造体の大きさでなければ、FALSE と hInstApp 5 と ERROR_ACCESS_DENIED で、hProcess は書かない。
//! - `Ex` の SEE_MASK_DOENVSUBST は lpFile と lpDirectory の `%名前%` を展開する (lpParameters はそのまま)。
//!
//! Windows が窓や関連付けのアプリを開く使い方 (.exe でない有るファイル、ディレクトリ、URL、SEE_MASK_FLAG_NO_UI の無い失敗、
//! open と runas でない登録のある動詞) は止まる。

mod finding;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_host::HostPath;
use sake_kernel32_core::codepage::wide;
use sake_kernel32_core::launch::shell::Outcome;
use sake_kernel32_core::launch::{Answer as Reporting, Given};
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{Handle, Number};
use sake_winapi::encoding::{Encoding, Form};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::ShellExecuteAt;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::FALSE;

use super::info::{self, Info, Mask, Read};
use super::{Verb, command_line, program_of, shown, verb_of};
use crate::cases::Shell32Case;
use crate::shell::{Shell, guest, refused};

/// 引数の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_PARAMETERS: usize = 32_767;

/// 見つけた実行ファイルを起こす頼み。起こせばスレッドを止め、読み込みの後に `answer` の形で答える。ファイルが無ければ戻る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// 実行ファイルの道筋。
    pub path: HostPath,
    /// 子のコマンド行。
    pub command: Vec<u16>,
    /// 起こし終えたときの答え方。
    pub answer: Reporting,
    /// 管理者に上げるか (動詞 runas)。
    pub elevated: bool,
    /// 子の現在のディレクトリ。
    pub directory: HostPath,
    /// 子の起動の情報の表示の指定。
    pub show: u16,
}

impl Ask for Launch {
    type Reply = ();
}

/// 呼んだ関数。起こせなかったときの知らせ方が決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Caller {
    /// `ShellExecute`。
    Plain,
    /// `ShellExecuteEx`。答えは構造体にも書く。
    Extended(ShellExecuteAt, Mask),
}

/// 起こす指定 (番地は 0 が NULL)。
#[derive(Clone, Copy, Debug)]
struct Asked {
    encoding: Encoding,
    verb: u32,
    file: u32,
    parameters: u32,
    directory: u32,
    show: u32,
}

/// 一手。
type Stepped = Result<Step<Launch, Caller>, Halt>;

impl Caller {
    /// 起こし終えたときの答え方。
    const fn reporting(self, encoding: Encoding) -> Reporting {
        match self {
            Caller::Plain => encoding.pick(Reporting::Instance, Reporting::InstanceWide),
            Caller::Extended(info, mask) => {
                let given = Given { process: mask.keeps_process(), pending: mask.pending() };
                encoding.pick(Reporting::Shell(info, given), Reporting::ShellWide(info, given))
            }
        }
    }

    /// `%名前%` を展開するか。
    const fn expands(self) -> bool {
        match self {
            Caller::Plain => false,
            Caller::Extended(_, mask) => mask.expands(),
        }
    }

    /// 起こせなかった訳 `outcome` を知らせる。
    ///
    /// # 契約
    /// - 拒む: SEE_MASK_FLAG_NO_UI の無い `ShellExecuteEx` (Windows は知らせの窓を出す)
    /// - 後: `ShellExecute` は hInstApp の値、`Ex` は構造体に書いて FALSE。最後のエラーは `error` @test(a_missing_file_is_reported_by_each_caller)
    fn failed(self, state: &mut dyn Shell, outcome: Outcome, error: WinError) -> Result<Answer, Halt> {
        match self {
            Caller::Plain => Ok(Answer::fail(error, outcome.instance())),
            Caller::Extended(_, mask) if !mask.quiet() => Err(refused(Shell32Case::UnmeasuredExecuteDialog)),
            Caller::Extended(info, _) => {
                outcome.write(&mut guest(state), info)?;
                Ok(Answer::fail(error, FALSE))
            }
        }
    }
}

/// 番地 `at` の文字列 (MAX_PATH まで)。NULL なら `None`。
fn text_of(state: &mut dyn Shell, at: u32, encoding: Encoding) -> Result<Option<Vec<u16>>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    sake_winfiles::volume::read_text(state.files(), Va::new(at), encoding).map(Some)
}

/// 番地 `at` の、`caller` の求めで `%名前%` を展開した名前。
fn name_of(state: &mut dyn Shell, at: u32, encoding: Encoding, caller: Caller) -> Result<Option<Vec<u16>>, Halt> {
    let text = text_of(state, at, encoding)?;
    match text {
        Some(text) if caller.expands() => {
            let code_page = state.code_page();
            sake_kernel32_core::environ::expand::expanded_units(state.files().environment(), &text, code_page).map(Some)
        }
        text => Ok(text),
    }
}

/// 番地 `at` の引数 (NULL なら空)。
fn parameters_of(state: &mut dyn Shell, at: u32, encoding: Encoding) -> Result<Vec<u16>, Halt> {
    if at == 0 {
        return Ok(Vec::new());
    }
    let (at, limit) = (Va::new(at), MAX_PARAMETERS.saturating_add(1));
    let text = match encoding {
        Encoding::Ansi => {
            let text = refuse_fault(guest(state).c_string(at, limit), Shell32Case::UnreadableExecuteText)?;
            let code_page = state.code_page();
            text.and_then(|text| wide(&text, code_page))
        }
        Encoding::Wide => refuse_fault(guest(state).wide_string(at, limit), Shell32Case::UnreadableExecuteText)?,
    };
    text.ok_or_else(|| refused(Shell32Case::UnreadableExecuteText))
}

/// 指定 `asked` を読み、実行ファイルを探して、起こすのを頼む。
///
/// # 契約
/// - 拒む: NULL のファイル、読めない文字列、測っていない動詞・名前・表示の指定、`ShellExecute` の runas、有るが `.exe` でないファイル
/// - 後: 見つかれば起こす頼み、無ければ [`Caller::failed`] の答え @test(a_program_is_launched_from_the_first_place)
///   @test(sake::guests shellrun::the_default_host_matches_windows)
fn execute(state: &mut dyn Shell, caller: Caller, asked: Asked) -> Stepped {
    let encoding = asked.encoding;
    let verb = match (verb_of(text_of(state, asked.verb, encoding)?.as_deref()), caller) {
        (None, _) | (Some(Verb::RunAs), Caller::Plain) => return Err(refused(Shell32Case::UnmeasuredVerb)),
        (Some(verb), _) => verb,
    };
    let file = name_of(state, asked.file, encoding, caller)?;
    let program = file.as_deref().and_then(program_of).ok_or_else(|| refused(Shell32Case::UnmeasuredFile))?;
    let directory = name_of(state, asked.directory, encoding, caller)?;
    let directory = finding::working(state.files(), directory.as_deref())?;
    let Some(path) = finding::found(state.files(), &program, &directory)? else {
        return caller.failed(state, Outcome::Missing, WinError::FILE_NOT_FOUND).map(Step::Done);
    };
    if verb == Verb::Unregistered {
        return caller.failed(state, Outcome::Unassociated, WinError::NO_ASSOCIATION).map(Step::Done);
    }
    let parameters = parameters_of(state, asked.parameters, encoding)?;
    let mut parts = Vec::with_capacity(path.parts().len());
    for part in path.parts() {
        parts.push(part.as_str().ok_or_else(|| refused(Shell32Case::UnmeasuredFile))?);
    }
    let command = command_line(&parts, &parameters);
    let launch = Launch { command, answer: caller.reporting(encoding), elevated: verb == Verb::RunAs, directory, show: shown(asked.show), path };
    Ok(Step::Ask(launch, caller))
}

/// 探した後に消えたファイルは、無いファイルと同じに答える。
fn vanished(state: &mut dyn Shell, caller: Caller) -> Stepped {
    caller.failed(state, Outcome::Missing, WinError::FILE_NOT_FOUND).map(Step::Done)
}

/// `ShellExecuteA`・`ShellExecuteW` `(窓, 動詞, ファイル, 引数, ディレクトリ, 表示)`。
///
/// # 契約
/// - 拒む: [`execute`] の拒むもの
/// - 後: 起こせば 0x2A と最後のエラー 0、無ければ 2 と ERROR_FILE_NOT_FOUND (guest/shellrun.golden)
///   @test(a_program_is_launched_from_the_first_place) @test(sake::guests shellrun::the_default_host_matches_windows)
pub struct ShellExecute<F>(PhantomData<F>);

impl<F: Form> Operation for ShellExecute<F> {
    type Args = (Handle, Va, Va, Va, Va, Number);
    type State<'a> = &'a mut dyn Shell;
    type Ask = Launch;
    type Next = Caller;

    fn start(state: &mut dyn Shell, (_window, verb, file, parameters, directory, show): Self::Args) -> Stepped {
        let asked = Asked { encoding: F::ENCODING, verb: verb.get(), file: file.get(), parameters: parameters.get(), directory: directory.get(), show: show.0 };
        execute(state, Caller::Plain, asked)
    }

    fn resume(state: &mut dyn Shell, caller: Caller, (): ()) -> Stepped {
        vanished(state, caller)
    }
}

/// `ShellExecuteExA`・`ShellExecuteExW` `(SHELLEXECUTEINFO)`。
///
/// # 契約
/// - 拒む: 読めない SHELLEXECUTEINFO、測っていない旗 ([`info::read`])、SEE_MASK_FLAG_NO_UI の無い失敗、[`execute`] の拒むもの
/// - 後: 起こせば hInstApp 0x2A と hProcess を書いて TRUE (runas は管理者に上げた子)。起こせなければ hInstApp と hProcess を書いて FALSE
///   (guest/shellrun.golden、guest/runas.golden、guest/shellmask.golden) @test(a_missing_file_is_reported_by_each_caller)
///   @test(sake::guests shellmask::the_default_host_matches_windows)
pub struct ShellExecuteEx<F>(PhantomData<F>);

impl<F: Form> Operation for ShellExecuteEx<F> {
    type Args = (ShellExecuteAt,);
    type State<'a> = &'a mut dyn Shell;
    type Ask = Launch;
    type Next = Caller;

    fn start(state: &mut dyn Shell, (info,): Self::Args) -> Stepped {
        let word = info.width();
        let bytes = refuse_fault(guest(state).read_vec(info.at(), host_len(info::size(word))), Shell32Case::UnreadableExecuteInfo)?;
        match info::read(&bytes, word).ok_or_else(|| refused(Shell32Case::UnmeasuredExecute))? {
            Read::WrongSize => {
                Outcome::Denied.write(&mut guest(state), info)?;
                Ok(Step::Done(Answer::fail(WinError::ACCESS_DENIED, FALSE)))
            }
            Read::Asked(Info { mask, verb, file, parameters, directory, show }) => {
                execute(state, Caller::Extended(info, mask), Asked { encoding: F::ENCODING, verb, file, parameters, directory, show })
            }
        }
    }

    fn resume(state: &mut dyn Shell, caller: Caller, (): ()) -> Stepped {
        vanished(state, caller)
    }
}
