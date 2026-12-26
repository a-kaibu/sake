//! スレッドのエラーの情報 (`SetErrorInfo`・`GetErrorInfo`)。Windows と同じく COM の側が持ち、oleaut32 の二つの関数はここを呼ぶ。
//!
//! 全て Windows 実機 (guest/errinfo.golden・guest/errgive.golden) で測った。情報はスレッドごとに一つ持つ。
//! - SetErrorInfo は、持っていた情報を Release してから、新しい情報を AddRef する。
//! - GetErrorInfo は、情報に IErrorInfo を QueryInterface で頼む。断られれば NULL を書いてその答えを返し、情報は持ったまま。受け取れば情報を
//!   Release して手放す。情報が無ければ NULL を書いて S_FALSE。
//! - 予約の引数が 0 でなければ E_INVALIDARG (GetErrorInfo は NULL を書く)。
//! - スレッドで初めて情報に触れた呼び出しは、最後のエラーを 0 にする。CoInitialize・OleInitialize を先に呼んでいれば変えない (guest/errtouch.golden)。
//! - 最後の CoUninitialize と、COM を初期化したまま終わるスレッドは、情報を Release して手放す。COM を初期化していないスレッドは、情報を
//!   Release しないまま終わる。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::args::Reserved;
use sake_ordered::BTreeMap;

use kome::{ProcessId, ThreadId};

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api};
use crate::win::{Env, Reply};
use crate::win::callback::{Arg, Then};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::Ole32;

use super::object::{Method, call};

#[cfg(kani)]
mod proofs;

/// ole32 の輸出するエラーの情報の関数 (oleaut32 の二つと同じ)。
pub static APIS: [Api; 2] = [
    api!(Ole32, "GetErrorInfo", get_error_info),
    api!(Ole32, "SetErrorInfo", set_error_info),
];

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// IID_IErrorInfo {1CF2B120-547D-101B-8E65-08002B2BD119}。
const IID_ERROR_INFO: [u8; 16] = [0x20, 0xB1, 0xF2, 0x1C, 0x7D, 0x54, 0x1B, 0x10, 0x8E, 0x65, 0x08, 0x00, 0x2B, 0x2B, 0xD1, 0x19];

/// 一つのスレッドの情報。情報に触れたスレッドだけが持つ。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
struct Slot {
    /// 持っている情報 (IErrorInfo を出すオブジェクト)。0 は無し。
    #[save(1)]
    held: u32,
}

impl Slot {
    /// 持つ情報を `new` にする。
    ///
    /// # 契約
    /// - 後: `new` を持ち、前に持っていた情報を返す @kani(ole_error_slot)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> u32)]
    const fn replace(&mut self, new: u32) -> u32 {
        core::mem::replace(&mut self.held, new)
    }

    /// 渡し終えた情報 `given` を手放す。
    ///
    /// # 契約
    /// - 後: `given` をまだ持っていれば手放す。渡す間に入れ替わっていれば、新しい情報のまま @kani(ole_error_slot)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    const fn give(&mut self, given: u32) -> bool {
        let whole = self.held == given;
        if whole {
            self.held = 0;
        }
        whole
    }
}

/// スレッドごとの情報。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Errors(BTreeMap<ThreadId, Slot>);

impl Errors {
    /// スレッド `thread` の欄を作る (初めての CoInitialize・SetErrorInfo・GetErrorInfo)。
    ///
    /// # 契約
    /// - 後: 欄がある。初めてなら真 @test(sake::guests errtouch::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> bool)]
    pub(in crate::win) fn touch(&mut self, thread: ThreadId) -> bool {
        let first = !self.0.contains_key(&thread);
        self.0.entry(thread).or_default();
        first
    }

    /// スレッド `thread` の情報を手放す (最後の CoUninitialize)。
    ///
    /// # 契約
    /// - 拒む: 情報を持っていなければ `None`
    /// - 後: 持っていた情報。触れたことは覚えたまま @test(sake::guests errgive::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub(in crate::win) fn abandon(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.get_mut(&thread).map(|slot| slot.replace(0)).filter(|held| *held != 0)
    }

    /// 終わるスレッド `thread` の覚えを消す。
    ///
    /// # 契約
    /// - 拒む: 情報を持っていなければ `None`
    /// - 後: 持っていた情報。スレッドの覚えは無い @test(sake::guests errgive::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも
    #[flux_rs::spec(fn(&mut Self, ThreadId) -> Option<u32>)]
    pub(in crate::win) fn thread_ends(&mut self, thread: ThreadId) -> Option<u32> {
        self.0.remove(&thread).map(|slot| slot.held).filter(|held| *held != 0)
    }
}

/// オブジェクトの関数が戻った後の続き。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Step {
    /// 前の情報を Release した。新しい情報を AddRef する。
    #[save(1)]
    Released {
        /// 新しい情報 (0 は無し)。
        #[save(1)]
        new: u32,
    },
    /// 情報に QueryInterface を頼んだ。
    #[save(2)]
    Asked {
        /// 頼んだ情報。
        #[save(1)]
        object: u32,
        /// GetErrorInfo の出力先。
        #[save(2)]
        out: u32,
    },
}

/// 手放した情報 `object` を Release し、`answer` を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: Release を呼び、戻ったら `answer` @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの関数を呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, answer: u32) -> Result<Reply, End> {
    call(ctx, object, Method::Release, Vec::new(), Then::Value(answer))
}

/// 呼んだスレッドのエラーの情報を手放し、Release を呼んでから 0 を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 情報が無ければすぐに 0 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
pub(super) fn let_go(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().errors.abandon(thread) {
        Some(object) => release(ctx, object, 0),
        None => Ok(Reply::Return(0)),
    }
}

/// 終わるスレッドが手放す情報 `object` の Release の番地。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ `SetErrorInfo` の `UnreadableHeldInfo`、kome の失敗なら `End`
/// - 後: 関数の表の Release の語 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<u32, End>)]
pub(in crate::win) fn releaser(process: ProcessId, env: &mut Env<'_>, object: u32) -> Result<u32, End> {
    const API: &str = "SetErrorInfo";
    let table = abi::read_value::<u32>(process, env, Va::new(object)).or_unsupported(API, Ole32Case::UnreadableHeldInfo)?;
    abi::read_value::<u32>(process, env, Va::new(table.wrapping_add(Method::Release.offset()))).or_unsupported(API, Ole32Case::UnreadableHeldInfo)
}

/// 呼んだスレッドが情報に触れたと覚える。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: スレッドの欄があり、COM の初期化も含めて初めてなら最後のエラーは 0 @test(sake::guests errtouch::the_default_host_matches_windows) @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を作った後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<(), End>)]
fn touch(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<(), End> {
    let thread = ctx.thread();
    if ctx.dll_mut().errors.touch(thread) { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// 新しい情報 `new` を AddRef する。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 無ければ S_OK、あれば AddRef を呼んで S_OK @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの関数を呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32) -> Result<Reply, End>)]
fn keep(ctx: &mut Ctx<'_, '_, Ole32>, new: u32) -> Result<Reply, End> {
    if new == 0 { Ok(Reply::Return(S_OK)) } else { call(ctx, new, Method::Keep, Vec::new(), Then::Value(S_OK)) }
}

/// 番地 `out` へ NULL を書いて `answer` を返す。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いて `answer` @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
fn nothing(ctx: &mut Ctx<'_, '_, Ole32>, out: u32, answer: u32) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(Va::new(out), &[0; 4])?, Reply::Return(answer)))
}

/// オブジェクトの関数が `result` を返した後の続き。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 前の情報の Release の後は新しい情報の AddRef。QueryInterface が断れば NULL とその答え、受け取れば情報を Release して S_OK @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
///
/// 篩型で絞らない: 答えはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Step, u32) -> Result<Reply, End>)]
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, Ole32>, step: Step, result: u32) -> Result<Reply, End> {
    match step {
        Step::Released { new } => keep(ctx, new),
        Step::Asked { out, .. } if result.cast_signed() < 0 => nothing(ctx, out, result),
        Step::Asked { object, .. } => {
            let thread = ctx.thread();
            let whole = ctx.dll_mut().errors.0.entry(thread).or_default().give(object);
            if whole { release(ctx, object, S_OK) } else { Ok(Reply::Return(S_OK)) }
        }
    }
}

/// `SetErrorInfo(予約, 情報)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 予約の引数が 0 でなければ E_INVALIDARG。他は持っていた情報を Release し、新しい情報を AddRef して持ち、S_OK @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持つ情報を入れ替えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Reserved, Va)) -> Result<Reply, End>)]
pub fn set_error_info(ctx: &mut Ctx<'_, '_, Ole32>, (reserved, new): (Reserved, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    touch(ctx)?;
    let thread = ctx.thread();
    let old = ctx.dll_mut().errors.0.entry(thread).or_default().replace(new.get());
    if old == 0 { keep(ctx, new.get()) } else { call(ctx, old, Method::Release, Vec::new(), Then::ErrorInfo(Step::Released { new: new.get() })) }
}

/// `GetErrorInfo(予約, 情報の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 予約の引数が 0 でなければ NULL を書いて E_INVALIDARG。情報が無ければ NULL を書いて S_FALSE。あれば IErrorInfo を頼む ([`returned`]) @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Reserved, Va)) -> Result<Reply, End>)]
pub fn get_error_info(ctx: &mut Ctx<'_, '_, Ole32>, (reserved, out): (Reserved, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return nothing(ctx, out.get(), E_INVALIDARG);
    }
    touch(ctx)?;
    let thread = ctx.thread();
    let object = ctx.dll().errors.0.get(&thread).map(|slot| slot.held).absent(Absent::NotFound, 0);
    if object == 0 {
        return nothing(ctx, out.get(), S_FALSE);
    }
    let rest = vec![Arg::Block(IID_ERROR_INFO.to_vec()), Arg::Value(out.get())];
    call(ctx, object, Method::Query, rest, Then::ErrorInfo(Step::Asked { object, out: out.get() }))
}
