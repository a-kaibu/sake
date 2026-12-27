//! メッセージの濾過の表と ChangeWindowMessageFilterEx (guest/userask.golden)。
//!
//! 整合性の低いプロセスから受け取ってよいメッセージの表を変える。sake のプロセスはどれも同じ整合性なので、表はメッセージの
//! 届き方を変えず、答えと最後のエラーだけを決める。

use sake_ordered::BTreeMap;

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::{Flags, Hwnd, MessageNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{AskCase, refused};
use crate::send::Windows;

/// MSGFLT_RESET。
const RESET: u32 = 0;
/// MSGFLT_ALLOW。
const ALLOW: u32 = 1;
/// MSGFLT_DISALLOW。
const DISALLOW: u32 = 2;
/// CHANGEFILTERSTRUCT の大きさ。
const STRUCT_SIZE: u32 = 8;
/// MSGFLTINFO_NONE。
const NONE: u32 = 0;
/// MSGFLTINFO_ALREADYALLOWED_FORWND。
const ALREADY_ALLOWED: u32 = 1;
/// MSGFLTINFO_ALREADYDISALLOWED_FORWND。
const ALREADY_DISALLOWED: u32 = 2;

/// 表の一つのメッセージの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// 足してある。
    Added,
    /// 足した後で除いた。
    Removed,
}

/// プロセスの濾過の表 (メッセージの番号の順) と、ウィンドウごとの濾過の表。
#[derive(Debug, Default, Save)]
pub struct MessageFilter {
    entries: Vec<(u16, Entry)>,
    windows: BTreeMap<(Hwnd, u16), Entry>,
}

impl MessageFilter {
    /// プロセスの表の `message` の状態。
    #[must_use]
    pub fn entry(&self, message: MessageNumber) -> Option<Entry> {
        let message = u16::try_from(message.0).ok()?;
        self.entries.binary_search_by_key(&message, |&(key, _)| key).ok().and_then(|at| self.entries.get(at)).map(|&(_, entry)| entry)
    }

    /// プロセスの表の `message` の状態を `entry` にする。
    ///
    /// # 契約
    /// - 後: [`MessageFilter::entry`] が `entry` を返す @test(process_entry_reads_back)
    pub fn set(&mut self, message: u16, entry: Entry) {
        match self.entries.binary_search_by_key(&message, |&(key, _)| key) {
            Ok(at) => {
                if let Some(slot) = self.entries.get_mut(at) {
                    slot.1 = entry;
                }
            }
            Err(at) => self.entries.insert(at, (message, entry)),
        }
    }
}

/// ウィンドウの表の指定と今の状態から、次の状態と ExtStatus。
///
/// # 契約
/// - 拒む: 指定したことのないメッセージの止める指定、止めた後で許す指定は `None`
/// - 後: 許すと [`Entry::Added`]、止めると [`Entry::Removed`]。ExtStatus はもう同じ状態なら 1 か 2、他は 0 @test(window_filter_status_tells_repeats)
const fn changed(allow: bool, old: Option<Entry>) -> Option<(Entry, u32)> {
    match (allow, old) {
        (true, None) => Some((Entry::Added, NONE)),
        (true, Some(Entry::Added)) => Some((Entry::Added, ALREADY_ALLOWED)),
        (false, Some(Entry::Added)) => Some((Entry::Removed, NONE)),
        (false, Some(Entry::Removed)) => Some((Entry::Removed, ALREADY_DISALLOWED)),
        (true, Some(Entry::Removed)) | (false, None) => None,
    }
}

/// ChangeWindowMessageFilterEx が読み書きするもの。
pub struct View<'a> {
    /// ウィンドウの持ち主。
    pub windows: &'a dyn Windows,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// デスクトップのウィンドウ。
    pub desktop: Hwnd,
    /// 濾過の表。
    pub filter: &'a mut MessageFilter,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

const fn invalid(error: WinError) -> Result<Answer, Halt> {
    Ok(Answer::fail(error, FALSE))
}

/// ChangeWindowMessageFilterEx。
///
/// # 契約
/// - 拒む: デスクトップか別のスレッドのウィンドウ、メッセージ 0 の MSGFLT_RESET、プロセスの表に足したメッセージ、測っていない
///   順の指定は `Halt`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、大きさの違う構造体・3 以上の指定・0x10000 以上のメッセージ・メッセージの
///   ある MSGFLT_RESET は ERROR_INVALID_PARAMETER で FALSE (何も変えない)。他は表を変えて ExtStatus を書き TRUE
///   @test(sake::guests userask::the_default_host_matches_windows) @test(window_filter_answers)
pub fn change_window_message_filter_ex(view: View<'_>, (hwnd, message, action, change): (Hwnd, MessageNumber, Flags, Va)) -> Result<Answer, Halt> {
    let View { windows, thread, desktop, filter, mut guest } = view;
    if hwnd == desktop {
        return Err(refused(AskCase::OtherThreadsWindow));
    }
    match windows.thread_of(hwnd) {
        None => return invalid(WinError::INVALID_WINDOW_HANDLE),
        Some(owner) if owner != thread => return Err(refused(AskCase::OtherThreadsWindow)),
        Some(_) => {}
    }
    let status = if change.get() == 0 {
        None
    } else {
        let [a, b, c, d, ..] = guest.read::<8>(change)?;
        if u32::from_le_bytes([a, b, c, d]) != STRUCT_SIZE {
            return invalid(WinError::INVALID_PARAMETER);
        }
        Some(change.wrapping_add(4))
    };
    let Ok(narrow) = u16::try_from(message.0) else { return invalid(WinError::INVALID_PARAMETER) };
    let allow = match action.0 {
        ALLOW => true,
        DISALLOW => false,
        RESET if narrow == 0 => return Err(refused(AskCase::FilterReset)),
        _ => return invalid(WinError::INVALID_PARAMETER),
    };
    if filter.entry(message).is_some() {
        return Err(refused(AskCase::FilterHistory));
    }
    let (entry, code) = changed(allow, filter.windows.get(&(hwnd, narrow)).copied()).ok_or_else(|| refused(AskCase::FilterHistory))?;
    if let Some(at) = status {
        guest.write(at, &code.to_le_bytes())?;
    }
    filter.windows.insert((hwnd, narrow), entry);
    Ok(Answer::new(TRUE))
}
