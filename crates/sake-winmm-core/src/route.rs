//! MCI の文字列の命令を、どの装置へ回すか。
//!
//! 規則は Windows 実機 (guest/mciwave.golden・mcistring.golden)。調べる順は、open、all、開いている別名、開いていない名前。

use kome::ThreadId;
use sake_winapi::step::Halt;

use crate::code::Code;
use crate::mci::{ALL, DeviceNames, MciCase, is_wave_name, known_type};
use crate::wave::decks::WaveDecks;
use crate::words::{Line, Opening, Order, Wrong};

#[cfg(test)]
mod tests;

/// 開いている装置の表。
pub trait OpenDevices: DeviceNames {
    /// 番号 `id` の装置は、ファイルの名前への play が開いたものか。
    fn opened_itself(&self, id: u32) -> bool;
    /// 開いている装置の番号と開いたスレッド (番号の小さい順)。
    fn owned(&self) -> Vec<(u32, Option<ThreadId>)>;
}

impl<R> OpenDevices for WaveDecks<R> {
    fn opened_itself(&self, id: u32) -> bool {
        self.auto_opened(id)
    }

    fn owned(&self) -> Vec<(u32, Option<ThreadId>)> {
        self.ids().into_iter().map(|id| (id, self.owner(id))).collect()
    }
}

/// 命令を回すのに見る状態。
pub struct Devices<'a> {
    /// WAVE の装置の表。
    pub waves: &'a dyn OpenDevices,
    /// 動画の装置が開いている。
    pub movie_open: bool,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 命令の行き先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// 入れ物を空にしてこの番号を答える。最後のエラーは変えない。
    Reject(Code),
    /// 装置を開く。
    Open {
        /// 名前。
        name: String,
        /// open の旗。
        opening: Opening,
    },
    /// 全ての WAVE の装置を閉じる (番号の小さい順)。
    CloseAll(Vec<u32>),
    /// 開いている装置への命令。
    Device {
        /// 装置の番号。
        id: u32,
        /// ファイルの名前への play が開いた装置 (最後のエラーを変えない)。
        opened_itself: bool,
        /// 命令。
        order: Order,
        /// 終わりまで待つ。
        wait: bool,
        /// 知らせを求めた。
        notify: bool,
    },
    /// ファイルの名前の装置を開いて、命令を一つして閉じる。
    AutoOpen {
        /// 名前。
        name: String,
        /// 命令。
        order: Order,
        /// 終わりまで待つ。
        wait: bool,
    },
    /// 開いていない別名。
    Miss,
}

/// 扱わない訳。
fn refused(case: MciCase) -> Halt {
    Halt::Refused(case.into())
}

/// 旗の語の誤りの行き先。
fn wrong(wrong: Wrong) -> Result<Route, Halt> {
    match wrong {
        Wrong::Code(code) => Ok(Route::Reject(code)),
        Wrong::Unmeasured => Err(refused(MciCase::UnmeasuredMciWord)),
    }
}

/// 読んだ命令 `line` の行き先。
///
/// # 契約
/// - 拒む: 測っていない語、open への知らせ、close の他の all、動画を開いたままの all、別のスレッドの装置、再生と停止の他の命令への知らせ、装置の種類の名前、WAVE のファイルの名前への測っていない命令
/// - 後: 読む段の誤りはその番号。開いていない名前は、知らせを求めれば MCIERR_NOTIFY_ON_AUTO_OPEN、WAVE のファイルの名前への play・status・capability・info は開いてする、他は開いていない別名 @test(prop_open_names_reach_their_device) @test(prop_unopened_names_follow_their_kind) @test(sake::guests mcistring::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない命令。
pub fn route(devices: Devices<'_>, line: Result<Line, Wrong>) -> Result<Route, Halt> {
    let Line { name, order, ending } = match line {
        Ok(line) => line,
        Err(unread) => return wrong(unread),
    };
    if let Ok(Order::Open(opening)) = order {
        return if ending.notify { Err(refused(MciCase::UnmeasuredMciNotify)) } else { Ok(Route::Open { name, opening }) };
    }
    if name.eq_ignore_ascii_case(ALL) {
        return all(devices, order == Ok(Order::Close) && !ending.notify);
    }
    let Some((id, owner)) = devices.waves.device_named(&name) else { return unopened(name, order, (ending.wait, ending.notify)) };
    if owner != devices.thread {
        return Err(refused(MciCase::MciOfOtherThread));
    }
    let order = match order {
        Ok(order) => order,
        Err(unread) => return wrong(unread),
    };
    if ending.notify && !matches!(order, Order::Play(_) | Order::Stop) {
        return Err(refused(MciCase::UnmeasuredMciNotify));
    }
    Ok(Route::Device { id, opened_itself: devices.waves.opened_itself(id), order, wait: ending.wait, notify: ending.notify })
}

/// `all` への命令。`closes` は知らせの無い close。
fn all(devices: Devices<'_>, closes: bool) -> Result<Route, Halt> {
    if !closes || devices.movie_open {
        return Err(refused(MciCase::DeviceTypeOrEmptyName));
    }
    let owned = devices.waves.owned();
    if owned.iter().any(|(_, owner)| *owner != Some(devices.thread)) {
        return Err(refused(MciCase::MciOfOtherThread));
    }
    Ok(Route::CloseAll(owned.into_iter().map(|(id, _)| id).collect()))
}

/// 開いていない名前への命令。
fn unopened(name: String, order: Result<Order, Wrong>, (wait, notify): (bool, bool)) -> Result<Route, Halt> {
    if known_type(&name) {
        return Err(refused(MciCase::DeviceTypeOrEmptyName));
    }
    if notify {
        return Ok(Route::Reject(Code::NotifyOnAutoOpen));
    }
    if !is_wave_name(&name) {
        return Ok(Route::Miss);
    }
    match order {
        Ok(Order::Close) => Ok(Route::Miss),
        Ok(order @ (Order::Play(_) | Order::Status(..) | Order::Capability(_) | Order::Product | Order::File)) => Ok(Route::AutoOpen { name, order, wait }),
        Ok(Order::Open(_) | Order::Stop | Order::Pause | Order::Resume | Order::Seek(_) | Order::SetUnit(_)) | Err(_) => Err(refused(MciCase::UnmeasuredAutoOpen)),
    }
}
