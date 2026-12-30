//! デスクトップとウィンドウステーション (`GetThreadDesktop`・`GetProcessWindowStation`・`GetUserObjectInformationA`・`W`)。
//! Windows 実機 (808、guest/deskname.golden) で測った:
//!
//! - どちらも尋ねるたびに同じハンドルを返し、最後のエラーは変えない。デスクトップの名前は `Default`、ウィンドウステーションは `WinSta0`。
//! - 名前か種類の文字列の入る入れ物なら TRUE で、大きさは A 版は ANSI の、W 版は UTF-16 の (終わりの 0 を含む) バイト。入らなければ
//!   ERROR_INSUFFICIENT_BUFFER で何も書かず、大きさは A 版でも UTF-16 のもの。
//! - NULL のハンドルは何も書かず、最後のエラーも変えずに FALSE。イベントのハンドルは大きさに 0 を書いて ERROR_INVALID_FUNCTION。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_kernel32_core::encoding::Encoding;
use sake_kernel32_core::handles::{Object, Session};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{DataLength, Handle, Index, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;

/// UOI_NAME。
const NAME: u32 = 2;
/// UOI_TYPE。
const TYPE: u32 = 3;

/// この関数の借りる状態。
pub struct View<'a> {
    /// ハンドルとスレッド。
    pub session: &'a mut dyn Session,
    /// 渡したハンドル。
    pub handed: &'a mut Handed,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 渡したハンドル (初めて尋ねたときに作り、閉じない)。
#[derive(Debug, Default, Save)]
pub struct Handed {
    /// デスクトップのハンドル。
    desktop: Option<Handle>,
    /// ウィンドウステーションのハンドル。
    station: Option<Handle>,
}

impl Handed {
    /// `named` の渡したハンドル。
    ///
    /// # 契約
    /// - 拒む: まだ渡していなければ `None`
    /// - 後: 覚えているハンドル @test(sake::guests deskname::the_default_host_matches_windows)
    const fn given(&self, named: Named) -> Option<Handle> {
        match named {
            Named::Desktop => self.desktop,
            Named::Station => self.station,
        }
    }

    /// `named` のハンドルとして `handle` を覚える。
    ///
    /// # 契約
    /// - 後: `named` の渡したハンドルは `handle` になる @test(sake::guests deskname::the_default_host_matches_windows)
    const fn keep(&mut self, named: Named, handle: Handle) {
        match named {
            Named::Desktop => self.desktop = Some(handle),
            Named::Station => self.station = Some(handle),
        }
    }
}

/// 名前のある user32 のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    /// デスクトップ。
    Desktop,
    /// ウィンドウステーション。
    Station,
}

impl Named {
    /// `index` (UOI_NAME・UOI_TYPE) の文字列。
    ///
    /// # 契約
    /// - 拒む: 他の `index` は `None`
    /// - 後: 名前か種類 (ASCII) @kani(user_object_texts) @test(sake::guests deskname::the_default_host_matches_windows)
    const fn text(self, index: u32) -> Option<&'static str> {
        match (self, index) {
            (Named::Desktop, NAME) => Some("Default"),
            (Named::Desktop, TYPE) => Some("Desktop"),
            (Named::Station, NAME) => Some("WinSta0"),
            (Named::Station, TYPE) => Some("WindowStation"),
            _ => None,
        }
    }
}

/// 長さ `len` の ASCII の文字列を `length` バイトの入れ物へ書くときの答え: 入るなら `Ok`、入らなければ `Err`。どちらも `*needed` に書く大きさ。
///
/// # 契約
/// - 拒む: 終わりの 0 を含めた文字列が入らなければ、UTF-16 の大きさの `Err`
/// - 後: 入れば、`chars` の大きさの `Ok` @kani(user_object_sizes) @test(sake::guests deskname::the_default_host_matches_windows)
const fn sized(len: u32, chars: Encoding, length: u32) -> Result<u32, u32> {
    let units = len.saturating_add(1);
    let wide = units.saturating_mul(2);
    let needed = match chars {
        Encoding::Ansi => units,
        Encoding::Wide => wide,
    };
    if length < needed { Err(wide) } else { Ok(needed) }
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl View<'_> {
    /// `named` の覚えているハンドルか、無ければ作ったハンドル。
    fn handed(&mut self, named: Named) -> Result<Answer, Halt> {
        if let Some(handle) = self.handed.given(named) {
            return Ok(Answer::new(handle.0));
        }
        let object = match named {
            Named::Desktop => Object::Desktop,
            Named::Station => Object::Station,
        };
        let handle = self.session.handles().insert(object).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        self.handed.keep(named, handle);
        Ok(Answer::new(handle.0))
    }

    /// `*needed` に大きさを書く (NULL なら書かない)。
    fn needed(&mut self, needed: Va, size: u32) -> Result<(), Halt> {
        if needed.get() == 0 {
            return Ok(());
        }
        refuse_fault(self.guest.write(needed, &size.to_le_bytes()), User32Case::UnwritableReceiver)
    }

    /// A 版か W 版の GetUserObjectInformation。
    fn information(&mut self, encoding: Encoding, (object, index, data, length, needed): InformationArgs) -> Result<Answer, Halt> {
        if object.0 == 0 {
            return Ok(Answer::new(FALSE));
        }
        let named = match self.session.handles().get(object) {
            Some(Object::Desktop) => Named::Desktop,
            Some(Object::Station) => Named::Station,
            Some(Object::Event(_)) => {
                self.needed(needed, 0)?;
                return Ok(Answer::fail(WinError::INVALID_FUNCTION, FALSE));
            }
            Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Key(..) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_)) | None => {
                return Err(refused(User32Case::InformationOfOtherObject));
            }
        };
        let text = named.text(index.0).ok_or_else(|| refused(User32Case::OtherObjectInformation))?;
        let len = u32::try_from(text.len()).ok().absent(Absent::PastEnd, u32::MAX);
        match sized(len, encoding, length.0) {
            Ok(size) => {
                let bytes: Vec<u8> = match encoding {
                    Encoding::Ansi => text.bytes().chain([0]).collect(),
                    Encoding::Wide => text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(),
                };
                refuse_fault(self.guest.write(data, &bytes), User32Case::UnwritableReceiver)?;
                self.needed(needed, size)?;
                Ok(Answer::new(TRUE))
            }
            Err(size) => {
                self.needed(needed, size)?;
                Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, FALSE))
            }
        }
    }
}

/// GetUserObjectInformation の引数 (ハンドル、番号、入れ物、入れ物のバイト、大きさの受け取り先)。
pub type InformationArgs = (Handle, Index, Va, DataLength, Va);

/// `GetProcessWindowStation`。
///
/// # Errors
///
/// ハンドルの表が尽きた。
///
/// # 契約
/// - 後: プロセスのウィンドウステーションの、いつも同じハンドル (最後のエラーは変えない) @test(each_object_keeps_one_handle) @test(sake::guests deskname::the_default_host_matches_windows)
pub fn get_process_window_station(mut state: View<'_>, (): ()) -> Result<Answer, Halt> {
    state.handed(Named::Station)
}

/// `GetThreadDesktop`。
///
/// # Errors
///
/// 0 でない、プロセスのスレッドでない番号は扱わない。ハンドルの表が尽きた。
///
/// # 契約
/// - 後: プロセスのスレッドの番号なら、いつも同じデスクトップのハンドル。0 は NULL @test(each_object_keeps_one_handle) @test(sake::guests deskname::the_default_host_matches_windows)
pub fn get_thread_desktop(mut state: View<'_>, (thread,): (ThreadNumber,)) -> Result<Answer, Halt> {
    if thread.0 == 0 {
        return Ok(Answer::new(0));
    }
    if !state.session.has_thread(thread.0) {
        return Err(refused(User32Case::DesktopOfOtherThread));
    }
    state.handed(Named::Desktop)
}

/// `GetUserObjectInformationA`。
///
/// # Errors
///
/// 名前と種類の他の番号、デスクトップ・ウィンドウステーション・イベントでないハンドル、書けない受け取り先は扱わない。
///
/// # 契約
/// - 後: NULL のハンドルは FALSE。イベントは大きさに 0 を書いて ERROR_INVALID_FUNCTION。文字列が入れば書いて TRUE、入らなければ ERROR_INSUFFICIENT_BUFFER で FALSE @test(a_text_is_written_only_into_a_buffer_that_holds_it) @test(sake::guests deskname::the_default_host_matches_windows)
pub fn get_user_object_information_a(mut state: View<'_>, args: InformationArgs) -> Result<Answer, Halt> {
    state.information(Encoding::Ansi, args)
}

/// `GetUserObjectInformationW`。
///
/// # Errors
///
/// [`get_user_object_information_a`] と同じ。
///
/// # 契約
/// - 後: 文字列を UTF-16 で書く [`get_user_object_information_a`] @test(a_text_is_written_only_into_a_buffer_that_holds_it) @test(sake::guests deskname::the_default_host_matches_windows)
pub fn get_user_object_information_w(mut state: View<'_>, args: InformationArgs) -> Result<Answer, Halt> {
    state.information(Encoding::Wide, args)
}
