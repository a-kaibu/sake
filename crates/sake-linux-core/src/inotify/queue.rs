//! 知らせの列と、`read` で渡す並び。

use super::{Event, Instance, IGNORED, MOST_EVENTS, Q_OVERFLOW, len64};
use crate::errno::Errno;

/// 並びの始めの四つの欄 (`wd`・`mask`・`cookie`・`len`) の長さ。
const HEADER: usize = 16;

/// 名前の欄の長さ: 名前と終わりの 0 を、16 の倍数に切り上げる。名前が無ければ 0。
///
/// # 契約
/// - 後: 16 の倍数で、名前より長い (名前が無ければ 0) @test(sake_linux_core::inotify::tests::records_are_padded_as_linux_does)
const fn padded(name: usize) -> usize {
    if name == 0 { 0 } else { name.saturating_add(1).next_multiple_of(HEADER) }
}

impl Event {
    const fn length(&self) -> usize {
        HEADER.saturating_add(padded(self.name.len()))
    }

    fn laid(&self, out: &mut Vec<u8>) {
        let name = match u32::try_from(padded(self.name.len())) {
            Ok(name) => name,
            Err(std::num::TryFromIntError { .. }) => u32::MAX,
        };
        out.extend_from_slice(&self.watch.to_le_bytes());
        out.extend_from_slice(&self.mask.to_le_bytes());
        out.extend_from_slice(&self.cookie.to_le_bytes());
        out.extend_from_slice(&name.to_le_bytes());
        let end = out.len().saturating_add(padded(self.name.len()));
        out.extend_from_slice(&self.name);
        out.resize(end, 0);
    }
}

impl<F: Copy + Ord> Instance<F> {
    /// 知らせを一つ積む。直前と同じものはまとめ、一杯なら代わりにあふれた知らせを一つだけ積む。
    pub(super) fn queued(&mut self, event: Event) {
        if self.queue.len() >= MOST_EVENTS {
            if self.queue.back().is_none_or(|last| last.mask != Q_OVERFLOW) {
                self.queue.push_back(Event { watch: -1, mask: Q_OVERFLOW, cookie: 0, name: Vec::new() });
            }
            return;
        }
        // (見張りが無くなった知らせの後には、まとめない)
        let same = self.queue.back().is_some_and(|last| last.mask != IGNORED && last.watch == event.watch && last.mask == event.mask && last.name == event.name);
        if !same {
            self.queue.push_back(event);
        }
    }

    /// まだ読まれていない知らせがあるか。
    ///
    /// # 契約
    /// - 後: あれば読める @test(sake_linux_core::inotify::tests::records_are_padded_as_linux_does)
    #[must_use]
    pub fn waiting(&self) -> bool {
        !self.queue.is_empty()
    }

    /// 列の知らせの並びのバイト数の和 (`FIONREAD`)。
    ///
    /// # 契約
    /// - 後: 全て読むと返る長さ @test(sake_linux_core::inotify::tests::records_are_padded_as_linux_does)
    #[must_use]
    pub fn queued_bytes(&self) -> u64 {
        let mut total = 0_u64;
        for event in &self.queue {
            total = total.saturating_add(len64(event.length()));
        }
        total
    }

    /// `room` バイトに入る分の知らせを、前から取り出す。
    ///
    /// # 契約
    /// - 拒む: 何も無ければ `Errno::Again`、始めの一つが入らなければ `Errno::Invalid`
    /// - 後: 取り出した知らせの並び。分けては渡さない @test(sake_linux_core::inotify::tests::a_read_takes_whole_records)
    pub fn read(&mut self, room: usize) -> Result<Vec<u8>, Errno> {
        let first = self.queue.front().ok_or(Errno::Again)?;
        if first.length() > room {
            return Err(Errno::Invalid);
        }
        let mut out = Vec::new();
        while let Some(next) = self.queue.front()
            && out.len().saturating_add(next.length()) <= room
        {
            next.laid(&mut out);
            self.queue.pop_front();
        }
        Ok(out)
    }
}
