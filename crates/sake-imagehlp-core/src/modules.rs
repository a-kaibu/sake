//! 読み込まれているモジュールの列挙 (`EnumerateLoadedModules64`・`W64`・`Ex`)。アプリの渡す関数を一つずつ呼ぶ。
//! 動きは guest/dbgmods.golden。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_kernel32_core::codepage::{self, CodePage};
use sake_kernel32_core::process::toolhelp::taking::image_size;
use sake_save::Save;
use sake_winapi::args::Handle;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use crate::symbols::own;

/// 互換層の DLL の基底は見出しの無い 1 ページで、その長さが番地の上の大きさ。
const STUB_PAGE: u32 = 0x1000;
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// NULL のプロセスと NULL の関数で Windows が最後のエラーに残す値 (STATUS_INVALID_HANDLE と STATUS_ACCESS_VIOLATION)。
const NO_PROCESS: WinError = WinError::code::<0xC000_0008>();
const NO_CALLBACK: WinError = WinError::code::<0xC000_0005>();

/// 読み込まれている一つのモジュール。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 基底。
    pub base: u32,
    /// Windows が覚えているパス (ANSI)。
    pub path: Vec<u8>,
}

/// 列挙の触る所。
pub trait Listing {
    /// 読み込まれているモジュール。先頭は実行ファイル。
    ///
    /// # Errors
    /// 読み込まれているモジュールの集まりかパスを測っていないとき。
    fn modules(&mut self) -> Result<Vec<Listed>, Halt>;
    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// プログラムの番地の幅。
    fn word(&mut self) -> Word;
    /// 名前を UTF-16 にする ANSI のコードページ。
    fn code_page(&mut self) -> CodePage;
}

/// 列挙の借り方。
pub trait Host {
    /// 借りる物。
    type Listing<'a>: Listing;
}

/// 文字の種類。
pub trait Chars {
    /// 名前の渡し方。
    const ENCODING: Encoding;
}

/// ANSI の名前で呼ぶ。
pub struct Ansi;
/// UTF-16 の名前で呼ぶ。
pub struct Wide;

impl Chars for Ansi {
    const ENCODING: Encoding = Encoding::Ansi;
}

impl Chars for Wide {
    const ENCODING: Encoding = Encoding::Wide;
}

/// 呼ぶ関数と、まだ渡していないモジュール。
#[derive(Clone, Debug, Save)]
pub struct Pending {
    callback: Va,
    context: Va,
    rest: Vec<Listed>,
}

/// `path` を関数に渡す、NUL で終わる中身。
fn name(path: &[u8], chars: Encoding, code_page: CodePage) -> Option<Vec<u8>> {
    let mut bytes = match chars {
        Encoding::Ansi => path.to_vec(),
        Encoding::Wide => codepage::wide(path, code_page)?.into_iter().flat_map(u16::to_le_bytes).collect(),
    };
    bytes.extend(match chars {
        Encoding::Ansi => [0].as_slice(),
        Encoding::Wide => [0, 0].as_slice(),
    });
    Some(bytes)
}

/// 関数の引数: 名前、基底 (64 ビット)、大きさ、呼ぶ側の値。
fn arguments(word: Word, name: Vec<u8>, module: &Listed, size: u32, context: Va) -> Vec<Argument> {
    let mut args = vec![Argument::Block(name)];
    match word {
        Word::Narrow => args.extend([Argument::Value(module.base), Argument::Value(0), Argument::Value(size), Argument::LongPtr(context.get().into())]),
        Word::Wide => args.extend([Argument::LongPtr(module.base.into()), Argument::Value(size), Argument::LongPtr(context.get().into())]),
    }
    args
}

/// `base` のモジュールが番地の上で占める大きさ。MZ の見出しがあれば SizeOfImage。
fn extent(guest: &mut Guest<'_>, base: Va) -> Result<u32, Halt> {
    let [magic] = guest.words::<1>(base)?;
    if magic == 0 { Ok(STUB_PAGE) } else { image_size(guest, base) }
}

/// 次のモジュールで関数を呼ぶ。残りが無ければ TRUE。
fn next<L: Listing>(mut state: L, chars: Encoding, mut pending: Pending) -> Result<Step<Invoke, Pending>, Halt> {
    if pending.rest.is_empty() {
        return Ok(Step::Done(Answer::new(TRUE)));
    }
    let module = pending.rest.remove(0);
    let size = extent(&mut state.guest(), Va::new(module.base))?;
    let name = name(&module.path, chars, state.code_page()).ok_or(Halt::Refused(crate::cases::ImagehlpCase::UnconvertedModulePath.into()))?;
    let args = arguments(state.word(), name, &module, size, pending.context);
    Ok(Step::Ask(Invoke { target: pending.callback.get(), args }, pending))
}

/// `EnumerateLoadedModules64(プロセス, 関数, 値)`。`C` は名前の文字の種類。
pub struct EnumerateLoadedModules<H, C>(PhantomData<(H, C)>);

impl<H: Host, C: Chars> Operation for EnumerateLoadedModules<H, C> {
    type Args = (Handle, Va, Va);
    type State<'a> = H::Listing<'a>;
    type Ask = Invoke;
    type Next = Pending;

    /// # 契約
    /// - 拒む: 現在のプロセスと NULL の他のハンドル、[`Listing::modules`] の拒むもの
    /// - 後: NULL のプロセスは STATUS_INVALID_HANDLE、NULL の関数は STATUS_ACCESS_VIOLATION で FALSE。他はモジュールを順に渡し、関数が FALSE を返すと止めて TRUE @test(the_callback_sees_each_module) @test(sake::guests dbgmods::the_default_host_matches_windows)
    fn start(mut state: Self::State<'_>, (process, callback, context): Self::Args) -> Result<Step<Invoke, Pending>, Halt> {
        if process.0 == 0 {
            return Ok(Step::Done(Answer::fail(NO_PROCESS, FALSE)));
        }
        own(process)?;
        if callback.get() == 0 {
            return Ok(Step::Done(Answer::fail(NO_CALLBACK, FALSE)));
        }
        let rest = state.modules()?;
        next(state, C::ENCODING, Pending { callback, context, rest })
    }

    fn resume(state: Self::State<'_>, pending: Pending, reply: Returned) -> Result<Step<Invoke, Pending>, Halt> {
        if reply.value == 0 {
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        next(state, C::ENCODING, pending)
    }
}
