//! 取得した DirectInput の装置へ、入力が届いたその場で出来事を渡す行き先。
//!
//! 装置が持つのは行き先の番号だけで、中身 ([`Feed`]) はここにある。出来事の通し番号は全ての装置で一つ。

use kome::{ObjectId, ProcessId};
use sake_input_core::dinput::queue::{Arrival, Feed, Stamp};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::Hwnd;

/// 行き先の装置の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Listener {
    /// キーボード。
    #[save(1)]
    Keyboard,
    /// dinput.dll のマウス。SendInput の絶対の位置の移動も画素の動きで受ける。
    #[save(2)]
    ClassicMouse,
    /// dinput8.dll のマウス。SendInput の絶対の位置の移動は位置の差で受ける。
    #[save(3)]
    Mouse,
}

/// 状態が変わったときと取得を失ったときに立てるイベント (SetEventNotification)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Alarm {
    /// イベントを持つプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// イベント。
    #[save(2)]
    pub event: ObjectId,
}

/// 一つの行き先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Watch {
    /// 出来事を受ける装置の中身。
    #[save(1)]
    pub feed: Feed,
    #[save(2)]
    listener: Listener,
    /// 前面に結び付いた取得のウィンドウと、取得したときまでに活性でなくなった回数。
    #[save(3)]
    window: Option<(Hwnd, u32)>,
    /// 取得しているか。
    #[save(4)]
    active: bool,
    /// 立てるイベント。
    #[save(5, absent = None)]
    alarm: Option<Alarm>,
}

impl Watch {
    /// 取得したばかりの装置の行き先。
    #[must_use]
    pub const fn new(feed: Feed, listener: Listener, window: Option<(Hwnd, u32)>, alarm: Option<Alarm>) -> Watch {
        Watch { feed, listener, window, active: true, alarm }
    }

    /// 出来事を受けるのをやめる (バッファは残す)。
    pub const fn stop(&mut self) {
        self.active = false;
    }
}

/// 一つの入力の出来事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Report {
    /// キー (DIK_*)。
    Key(u8, bool),
    /// ボタン (0 は左、1 は右、2 は中) が変わった。
    Button(u8, bool),
    /// ホイールの回転。
    Wheel(i32),
    /// 画素の動き。
    Move([i32; 2]),
    /// SendInput の絶対の位置 (0 から 65535) と、画素の動き。
    Place {
        /// 位置。
        at: [i32; 2],
        /// 画素の動き。
        by: [i32; 2],
    },
}

/// 行き先の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Feeds {
    #[save(1)]
    watches: BTreeMap<u32, Watch>,
    /// 最後に渡した番号。
    #[save(2)]
    last: u32,
    /// 受ける行き先に届いた入力の出来事の数 (dwSequence)。
    #[save(3)]
    events: u32,
}

impl Feeds {
    /// 行き先を加えて、その番号 (1 から) を返す。
    ///
    /// # 契約
    /// - 後: 番号で引くと `watch`。番号は使い回さない @test(numbers_are_never_reused)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行き先はどれでも (加えるだけ)
    pub fn open(&mut self, watch: Watch) -> u32 {
        self.last = self.last.wrapping_add(1);
        self.watches.insert(self.last, watch);
        self.last
    }

    /// 番号 `number` の行き先を捨てる。
    pub fn close(&mut self, number: u32) {
        self.watches.remove(&number);
    }

    /// 番号 `number` の行き先。
    #[must_use]
    pub fn get(&self, number: u32) -> Option<&Watch> {
        self.watches.get(&number)
    }

    /// 番号 `number` の行き先。
    pub fn get_mut(&mut self, number: u32) -> Option<&mut Watch> {
        self.watches.get_mut(&number)
    }

    /// ウィンドウ `hwnd` が `now` 回目に活性でなくなったときに、取得を失う行き先の立てるイベント。
    ///
    /// # 契約
    /// - 後: 取得していて、前の回数で `hwnd` に結び付いた行き先のイベント @test(sake::guests dinputnotify::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (比べるだけ)
    #[must_use]
    pub(crate) fn lost(&self, hwnd: Hwnd, now: u32) -> Vec<Alarm> {
        let bound = Some((hwnd, now.wrapping_sub(1)));
        let mut alarms = Vec::new();
        for watch in self.watches.values() {
            if watch.active && watch.window == bound {
                alarms.extend(watch.alarm);
            }
        }
        alarms
    }

    /// 時刻 `time` の出来事 `report` を、受けている行き先に渡し、状態が変わった行き先の立てるイベントを返す。`deactivations` はウィンドウが活性でなくなった回数。
    ///
    /// # 契約
    /// - 後: 取得していて、前面に結び付いていればそのウィンドウがまだ活性を失っていない同じ種類の行き先に渡す。渡す行き先があるときだけ通し番号を一つ進める @test(only_live_listeners_of_the_kind_receive) @test(sake::guests dinputdata::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 出来事はどれでも (渡すだけ)
    pub(crate) fn report(&mut self, report: Report, time: u32, deactivations: impl Fn(Hwnd) -> Option<u32>) -> Vec<Alarm> {
        let sequence = self.events.wrapping_add(1);
        let stamp = Stamp { sequence, time };
        let mut reached = false;
        let mut alarms = Vec::new();
        for watch in self.watches.values_mut() {
            let lost = watch.window.is_some_and(|(hwnd, seen)| deactivations(hwnd) != Some(seen));
            if !watch.active || lost {
                continue;
            }
            let feed = &mut watch.feed;
            let arrival = match (watch.listener, report) {
                (Listener::Keyboard, Report::Key(key, down)) => feed.key(key, down, stamp),
                (Listener::ClassicMouse | Listener::Mouse, Report::Button(button, down)) => feed.button(button, down, stamp),
                (Listener::ClassicMouse | Listener::Mouse, Report::Wheel(wheel)) => feed.moved([0, 0, wheel], stamp),
                (Listener::ClassicMouse | Listener::Mouse, Report::Move([x, y])) | (Listener::ClassicMouse, Report::Place { by: [x, y], .. }) => feed.moved([x, y, 0], stamp),
                (Listener::Mouse, Report::Place { at, .. }) => feed.place(at, stamp),
                (Listener::Keyboard, Report::Button(..) | Report::Wheel(_) | Report::Move(_) | Report::Place { .. })
                | (Listener::ClassicMouse | Listener::Mouse, Report::Key(..)) => Arrival::Ignored,
            };
            match arrival {
                Arrival::Ignored => {}
                Arrival::Unchanged => reached = true,
                Arrival::Changed => {
                    reached = true;
                    alarms.extend(watch.alarm);
                }
            }
        }
        if reached {
            self.events = sequence;
        }
        alarms
    }
}

#[cfg(test)]
mod tests {
    use super::{Feeds, Listener, Report, Watch};
    use crate::input::Hwnd;
    use sake_input_core::dinput::layout::Layout;
    use sake_input_core::dinput::queue::{Buffer, Feed, Shape};

    fn watch(listener: Listener, window: Option<(Hwnd, u32)>) -> Watch {
        let layout = if listener == Listener::Keyboard { Layout::Keyboard } else { Layout::Mouse };
        Watch::new(Feed::new(Shape::new(layout, None), Buffer::new(16), false, [0; 3]), listener, window, None)
    }

    fn read(feeds: &mut Feeds, number: u32) -> Vec<(u32, u32)> {
        feeds.get_mut(number).unwrap().feed.buffer_mut().read(16, false).items.iter().map(|item| (item.offset, item.data)).collect()
    }

    #[test]
    fn only_live_listeners_of_the_kind_receive() {
        let mut feeds = Feeds::default();
        let keys = feeds.open(watch(Listener::Keyboard, None));
        let mouse = feeds.open(watch(Listener::Mouse, Some((Hwnd(5), 0))));
        let classic = feeds.open(watch(Listener::ClassicMouse, None));
        feeds.report(Report::Key(30, true), 1, |_| Some(0));
        feeds.report(Report::Place { at: [0, 0], by: [3, 0] }, 2, |_| Some(0));
        feeds.report(Report::Place { at: [640, 0], by: [10, 0] }, 3, |_| Some(0));
        feeds.report(Report::Button(0, true), 4, |_| Some(1));
        assert_eq!(read(&mut feeds, keys), [(30, 0x80)]);
        assert_eq!(read(&mut feeds, mouse), [(0, 640)]);
        assert_eq!(read(&mut feeds, classic), [(0, 3), (0, 10), (12, 0x80)]);
        feeds.get_mut(classic).unwrap().stop();
        feeds.report(Report::Button(0, false), 5, |_| Some(0));
        assert_eq!(read(&mut feeds, classic), []);
    }

    #[test]
    fn numbers_are_never_reused() {
        let mut feeds = Feeds::default();
        let first = feeds.open(watch(Listener::Keyboard, None));
        feeds.close(first);
        assert!(feeds.get(first).is_none());
        assert_ne!(feeds.open(watch(Listener::Keyboard, None)), first);
    }
}
