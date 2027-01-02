//! `StackWalk64` と `StackWalkEx`。x86 は EBP の鎖、x64 は `.pdata` の巻き戻し。動きは guest/stackwalk.golden と guest/stackframe.golden。
//! `StackWalkEx` は同じ辿り方で、インラインの枠の欄も書く (guest/stackex.golden)。
//!
//! アプリの渡す関数 (メモリの読み取り・関数の表・モジュールの基底) は、答えを覚えながら一つずつ呼ぶ。覚えた答えに無いものが要る
//! たびに呼び、同じ計算を初めからやり直す。

mod extended;
mod frame;
mod source;
#[cfg(test)]
mod tests;
mod x64;
mod x86;

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::args::{Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use crate::cases::ImagehlpCase;
use frame::StackFrame;
pub use extended::{StackWalkEx, inline_context};
pub use source::Images;
use source::{Callbacks, Query, Source, Stop};

/// IMAGE_FILE_MACHINE_I386 と AMD64。
const I386: u32 = 0x14C;
const AMD64: u32 = 0x8664;

/// 読み込んだモジュールの表の借り方。
pub trait Host {
    /// 借りた表。
    type Images<'a>: Images;
}

/// `StackWalk64` が借りるもの。
pub struct Walking<'a, I> {
    /// SymInitialize しているか。
    pub sessions: &'a crate::symbols::Sessions,
    /// 読み込んだモジュール。
    pub images: I,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// プログラムの番地の幅。
    pub word: Word,
}

/// 引数。
type Args = (Flags, Handle, Handle, Va, Va, Va, Va, Va, Va);

/// 呼んだ関数。
#[derive(Clone, Copy, Debug, Save)]
enum Form {
    /// STACKFRAME64 を辿る。
    Walk64,
    /// STACKFRAME_EX を辿る。
    Extended,
}

/// 呼んだ関数を待つ間の続き。
#[derive(Clone, Debug, Save)]
pub struct Pending {
    form: Form,
    frame: Va,
    context: Va,
    callbacks: Callbacks,
    asked: Query,
}

/// `StackWalk64(機械, プロセス, スレッド, STACKFRAME64, CONTEXT, 読み取り, 関数の表, 基底, 番地の変換)`。
pub struct StackWalk64<H>(PhantomData<H>);

impl<H: Host> Operation for StackWalk64<H> {
    type Args = Args;
    type State<'a> = Walking<'a, H::Images<'a>>;
    type Ask = Invoke;
    type Next = Pending;

    /// # 契約
    /// - 拒む: この機械でない指定、現在のプロセスの他のハンドル、番地の変換の関数、平らでない番地、x86 の初めのフレーム 0 (Windows は落ちる)、x64 の CONTEXT なしと AddrPC との食い違い、FPO の記録を返す関数の表
    /// - 後: 辿れば TRUE、戻り先が 0 のフレームの次は FALSE @test(the_x86_walk_follows_the_chain) @test(sake::guests stackframe::the_default_host_matches_windows)
    fn start(state: Self::State<'_>, args: Args) -> Result<Step<Invoke, Pending>, Halt> {
        begin(state, Form::Walk64, args)
    }

    fn resume(state: Self::State<'_>, next: Pending, reply: Returned) -> Result<Step<Invoke, Pending>, Halt> {
        resumed(state, next, &reply)
    }
}

/// 呼んだ関数の答えを覚えてから辿り直す。
fn resumed<I: Images>(mut state: Walking<'_, I>, mut next: Pending, reply: &Returned) -> Result<Step<Invoke, Pending>, Halt> {
    next.callbacks.answered(&mut state.guest, next.asked, reply)?;
    walk(state, next.form, next.frame, next.context, next.callbacks)
}

/// 引数を確かめて、辿り始める。
fn begin<I: Images>(state: Walking<'_, I>, form: Form, (machine, process, _, frame, context, read, table, base, translate): Args) -> Result<Step<Invoke, Pending>, Halt> {
    let native = match state.word {
        Word::Narrow => I386,
        Word::Wide => AMD64,
    };
    if machine.0 != native {
        return Err(Halt::Refused(ImagehlpCase::ForeignMachine.into()));
    }
    if process.0 != 0xFFFF_FFFF {
        return Err(Halt::Refused(ImagehlpCase::OtherProcessSymbols.into()));
    }
    if translate.get() != 0 {
        return Err(Halt::Refused(ImagehlpCase::TranslateRoutine.into()));
    }
    let callbacks = Callbacks::new(process.0, [read, table, base]);
    walk(state, form, frame, context, callbacks)
}

/// 覚えた答えで一フレーム辿る。足りなければ関数を呼ぶ。
fn walk<I: Images>(mut state: Walking<'_, I>, form: Form, frame: Va, context: Va, callbacks: Callbacks) -> Result<Step<Invoke, Pending>, Halt> {
    let before = StackFrame::read(&mut state.guest, frame)?;
    let mut source = Source { callbacks: &callbacks, images: &state.images, guest: state.guest.reborrow() };
    let walked = match state.word {
        Word::Narrow => x86::step(&mut source, &before, context),
        Word::Wide => x64::step(&mut source, &before, context),
    };
    let walked = match walked {
        Ok(walked) => walked,
        Err(Stop::Halt(halt)) => return Err(halt),
        Err(Stop::Unreadable) => return Err(Halt::Refused(ImagehlpCase::DamagedUnwindData.into())),
        Err(Stop::Ask(asked)) => {
            let call = callbacks.call(asked, state.word)?;
            return Ok(Step::Ask(call, Pending { form, frame, context, callbacks, asked }));
        }
    };
    // x64 の最後のエラーは、番地のモジュールの表を引けたかで決まる。
    let found = || walked.frame.as_ref().is_some_and(|after| u32::try_from(after.pc).is_ok_and(|at| at > 0x7FFF_FFFF || state.images.base_at(at).is_some()));
    let missing = match state.word {
        Word::Wide if state.sessions.opened_any() && found() => WinError::SUCCESS,
        Word::Narrow | Word::Wide => WinError::INVALID_ADDRESS,
    };
    let error = walked.error.absent(Absent::NotFound, missing);
    if let Some(after) = walked.frame {
        after.write(&mut state.guest, frame)?;
        match form {
            Form::Walk64 => {}
            Form::Extended => extended::write_inline(&mut state.guest, frame, before.walked, walked.moved)?,
        }
    }
    if let Some(registers) = walked.context {
        state.guest.write(context, &registers)?;
    }
    Ok(Step::Done(Answer::fail(error, u32::from(walked.moved))))
}

/// 一フレーム辿った結果。
struct Walked {
    /// 次のフレームがあったか。
    moved: bool,
    /// 書く STACKFRAME64。
    frame: Option<StackFrame>,
    /// 書く CONTEXT の像。
    context: Option<Vec<u8>>,
    /// 決まった最後のエラー。
    error: Option<WinError>,
}

impl Walked {
    /// これより先のフレームが無い。
    const fn end(error: Option<WinError>) -> Self {
        Self { moved: false, frame: None, context: None, error }
    }
}
