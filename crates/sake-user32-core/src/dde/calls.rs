//! DDEML の関数の処理 (guest/dde.golden・dde2.golden・dde3.golden・dde4.golden・dde5.golden)。
//!
//! 無効な実体と文字コードの指定は、呼んだスレッドの全ての実体にエラーを残す。関数の最後のエラーは、実体を始めて作るとき、
//! DdeConnect、成功した DdeUninitialize だけが 0 にする。

mod strings;

use sake_winapi::encoding::Encoding;
use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

pub use strings::{Strings, compare, create, free, keep, query};

use super::{Dde, INVALID_PARAMETER, Instance, NO_CONVERSATION};

sake_core::cases! {
    /// DDEML の扱わない使い方。
    DdeCase {
        OtherThread = "別のスレッドが作った DDEML の実体",
        LocalConversation = "同じプロセスの他の実体がサービス名を登録した後の DdeConnect",
        Registration = "コールバックを持つ他の実体がある時の DdeNameService の登録",
        QueryCodePage = "0・1004・1200 でない文字コードの、NULL の文字列か W の大きさを問う DdeQueryString",
        QueryBuffer = "大きさ 0 の入れ物や、消えた文字列・NULL を大きさだけ問う DdeQueryString",
        KeepOther = "アトムでない番号の DdeKeepStringHandle",
        SplitCharacter = "2 バイトの文字の途中で切れる DdeQueryString",
        InvalidText = "CP932 として正しくない文字列",
        OutOfStrings = "尽きた文字列ハンドルの番号",
    }
}

fn refused(case: DdeCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// GetSystemMetrics と共にする、プロセスで一度だけの準備。最初の実体を作る DdeInitialize が済ませる (guest/dde5.golden)。
pub trait MetricsPreparation {
    /// 準備が済んだことにする。
    fn first_instance(&mut self);
}

/// DDEML の状態と呼んだスレッドと、そのメモリ。
pub struct View<'a> {
    /// DDEML の状態。
    pub dde: &'a mut Dde,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// ANSI のコードページ。
    pub page: CodePage,
    /// GetSystemMetrics と共にする準備。
    pub metrics: &'a mut dyn MetricsPreparation,
}

impl Dde {
    /// 生きていてスレッド `thread` の作った実体。無ければ `None`。
    ///
    /// # Errors
    ///
    /// 別のスレッドの実体。
    fn instance(&mut self, id: u32, thread: ThreadId) -> Result<Option<&mut Instance>, Halt> {
        match self.instances.get_mut(&id) {
            Some(instance) if instance.thread == thread => Ok(Some(instance)),
            Some(_) => Err(refused(DdeCase::OtherThread)),
            None => Ok(None),
        }
    }

    /// 呼んだスレッドの全ての実体に、無効な引数のエラーを残す。
    fn invalid(&mut self, thread: ThreadId) {
        for instance in self.instances.values_mut() {
            if instance.thread == thread {
                instance.error = INVALID_PARAMETER;
            }
        }
    }

    /// 実体 `id` が使えるか。使えなければエラーを残す。
    ///
    /// # Errors
    ///
    /// 別のスレッドの実体。
    fn usable(&mut self, id: u32, thread: ThreadId) -> Result<bool, Halt> {
        let live = self.instance(id, thread)?.is_some();
        if !live {
            self.invalid(thread);
        }
        Ok(live)
    }
}

/// `DdeInitialize(&実体, コールバック, フィルタ, 予約)`。
///
/// # Errors
///
/// 読み書きできない番地か、別のスレッドの実体。
pub fn initialize(view: View<'_>, (at, callback, _filter, reserved): (Va, Ptr, Flags, Number)) -> Result<Answer, Halt> {
    let View { dde, thread, mut guest, metrics, .. } = view;
    if reserved.0 != 0 {
        return Ok(Answer::new(INVALID_PARAMETER));
    }
    let id = u32::from_le_bytes(guest.read(at)?);
    if id != 0 {
        let code = if dde.instance(id, thread)?.is_some() { 0 } else { INVALID_PARAMETER };
        return Ok(Answer::new(code));
    }
    let first = !dde.instances.values().any(|instance| instance.thread == thread);
    let id = dde.last.saturating_add(1);
    guest.write(at, &id.to_le_bytes())?;
    dde.last = id;
    dde.instances.insert(id, Instance { thread, error: 0, callback: callback != Ptr::new(0) });
    if !first {
        return Ok(Answer::new(0));
    }
    metrics.first_instance();
    Ok(Answer::fail(WinError::SUCCESS, 0))
}

/// `DdeCreateStringHandleA`。
///
/// # Errors
///
/// [`create`] と同じ。
pub fn create_a(view: View<'_>, args: (Number, Va, Flags)) -> Result<Answer, Halt> {
    let strings = Strings { encoding: Encoding::Ansi, page: view.page };
    create(view, strings, args)
}

/// `DdeCreateStringHandleW`。
///
/// # Errors
///
/// [`create`] と同じ。
pub fn create_w(view: View<'_>, args: (Number, Va, Flags)) -> Result<Answer, Halt> {
    let strings = Strings { encoding: Encoding::Wide, page: view.page };
    create(view, strings, args)
}

/// `DdeQueryStringA`。
///
/// # Errors
///
/// [`query`] と同じ。
pub fn query_a(view: View<'_>, args: (Number, Handle, Va, Number, Flags)) -> Result<Answer, Halt> {
    let strings = Strings { encoding: Encoding::Ansi, page: view.page };
    query(view, strings, args)
}

/// `DdeQueryStringW`。
///
/// # Errors
///
/// [`query`] と同じ。
pub fn query_w(view: View<'_>, args: (Number, Handle, Va, Number, Flags)) -> Result<Answer, Halt> {
    let strings = Strings { encoding: Encoding::Wide, page: view.page };
    query(view, strings, args)
}

/// `DdeUninitialize(実体)`。
///
/// # Errors
///
/// 別のスレッドの実体。
pub fn uninitialize(view: View<'_>, (instance,): (Number,)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(FALSE));
    }
    dde.instances.remove(&instance.0);
    dde.names.retain(|&(owner, _)| owner != instance.0);
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}

/// `DdeGetLastError(実体)`。読んだエラーは消える。
///
/// # Errors
///
/// 別のスレッドの実体。
pub fn last_error(view: View<'_>, (instance,): (Number,)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    let error = dde.instance(instance.0, thread)?.map(|instance| core::mem::take(&mut instance.error));
    Ok(Answer::new(error.absent(Absent::NotFound, INVALID_PARAMETER)))
}

/// `DdeConnect(実体, サービス, 話題, 文脈)`。他のプロセスは無く、自分の登録した名前は自分に答えないので (guest/dde5.golden)、
/// 答える相手はいない。
///
/// # Errors
///
/// 他の実体がサービス名を登録した後か、別のスレッドの実体。
pub fn connect(view: View<'_>, (instance, _service, _topic, _context): (Number, Handle, Handle, Va)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    let registered = dde.names.iter().any(|&(owner, _)| owner != instance.0);
    let Some(instance) = dde.instance(instance.0, thread)? else { return Ok(Answer::new(0)) };
    if registered {
        return Err(refused(DdeCase::LocalConversation));
    }
    instance.error = NO_CONVERSATION;
    Ok(Answer::fail(WinError::SUCCESS, 0))
}

/// DNS_REGISTER。
const REGISTER: u32 = 1;
/// DNS_UNREGISTER。
const UNREGISTER: u32 = 2;

/// `DdeNameService(実体, 名前, 予約, 指図)`。指図の内容によらず 0 でない値を返す。
///
/// # Errors
///
/// コールバックを持つ他の実体がある時の登録か、別のスレッドの実体。
pub fn name_service(view: View<'_>, (instance, name, _reserved, command): (Number, Handle, Handle, Flags)) -> Result<Answer, Halt> {
    let View { dde, thread, .. } = view;
    if !dde.usable(instance.0, thread)? {
        return Ok(Answer::new(0));
    }
    if command.0 & REGISTER != 0 && name.0 != 0 {
        if dde.instances.iter().any(|(&id, other)| id != instance.0 && other.callback) {
            return Err(refused(DdeCase::Registration));
        }
        dde.names.insert((instance.0, name.0));
    }
    if command.0 & UNREGISTER != 0 {
        dde.names.retain(|&(owner, registered)| owner != instance.0 || (name.0 != 0 && registered != name.0));
    }
    Ok(Answer::new(TRUE))
}
