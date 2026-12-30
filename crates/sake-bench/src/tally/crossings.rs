//! 境界を越えた回数。

use super::*;

/// ホストの境界の数。欄を足したら [`Crossings::rows`] にも並べる (分けて読むので、並べ忘れるとビルドが通らない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crossings {
    /// `Namespace::open`
    pub open: u64,
    /// `Namespace::change`
    pub change: u64,
    /// `Namespace::relocate`
    pub relocate: u64,
    /// `Namespace::link`
    pub link: u64,
    /// `Namespace::identify`
    pub identify: u64,
    /// `Namespace::list`
    pub list: u64,
    /// `Namespace::close`
    pub close: u64,
    /// `Transfers::submit`
    pub submit: u64,
    /// `Transfers::cancel`
    pub cancel: u64,
    /// `Transfers::poll` (終端が無くても数える)
    pub poll: u64,
    /// `Transfers::next_ready`
    pub next_ready: u64,
    /// `Transfers::await_ready`
    pub await_ready: u64,
    /// `Clock::now`
    pub now: u64,
    /// `Clock::wall`
    pub wall: u64,
    /// `Clock::sleep_until`
    pub sleep: u64,
    /// `Clock::ran`
    pub ran: u64,
    /// `Console::write`
    pub console: u64,
    /// `Control::begin`
    pub begin: u64,
    /// `Control::halted`
    pub halted: u64,
    /// `Speaker::sound`
    pub sound: u64,
    /// `Screen::frame`
    pub frame: u64,
    /// `Browser::page`
    pub page: u64,
    /// `Input::input`
    pub input: u64,
    /// `Input::next_input`
    pub next_input: u64,
    /// 書き込みの要求が運んだバイト (`Transfer::Write` の内容)。
    pub write_bytes: u64,
    /// 読み出しの要求の長さの和 (`Transfer::Read` の len)。
    pub read_bytes: u64,
    /// 終端が返した内容のバイト (`Finished::data`)。
    pub finished_bytes: u64,
    /// コンソールへ書いたバイト。
    pub console_bytes: u64,
    /// 画面の画素のバイト。
    pub frame_bytes: u64,
    /// 鳴らした PCM のバイト。
    pub sound_bytes: u64,
    /// HTML の部品へ渡した文書のバイト。
    pub page_bytes: u64,
}

impl Crossings {
    /// 名前と値の組 (名前は表の欄の名前。`host.` で始まる)。
    ///
    /// # 契約
    /// - 後: 全ての欄を一つずつ、違う名前で並べた組 @test(every_crossing_has_its_own_row)
    #[must_use]
    pub const fn rows(self) -> [(&'static str, u64); 31] {
        let Crossings { open, change, relocate, link, identify, list, close, submit, cancel, poll, next_ready, await_ready, now, wall, sleep, ran, console, begin, halted, sound, frame, page, input, next_input, write_bytes, read_bytes, finished_bytes, console_bytes, frame_bytes, sound_bytes, page_bytes } = self;
        [
            ("host.open", open),
            ("host.change", change),
            ("host.relocate", relocate),
            ("host.link", link),
            ("host.identify", identify),
            ("host.list", list),
            ("host.close", close),
            ("host.submit", submit),
            ("host.cancel", cancel),
            ("host.poll", poll),
            ("host.next_ready", next_ready),
            ("host.await_ready", await_ready),
            ("host.now", now),
            ("host.wall", wall),
            ("host.sleep", sleep),
            ("host.ran", ran),
            ("host.console", console),
            ("host.begin", begin),
            ("host.halted", halted),
            ("host.sound", sound),
            ("host.frame", frame),
            ("host.page", page),
            ("host.input", input),
            ("host.next_input", next_input),
            ("host.write_bytes", write_bytes),
            ("host.read_bytes", read_bytes),
            ("host.finished_bytes", finished_bytes),
            ("host.console_bytes", console_bytes),
            ("host.frame_bytes", frame_bytes),
            ("host.sound_bytes", sound_bytes),
            ("host.page_bytes", page_bytes),
        ]
    }
}

/// 一つ足す (u64 の上限で止まる)。
///
/// # 契約
/// - 後: `count` を一つ増やす (上限で止まる) @test(a_tallied_host_runs_the_same_as_the_bare_host)
pub(super) const fn bump(count: &mut u64) {
    *count = count.saturating_add(1);
}

/// `bytes` バイトを足す (u64 の上限で止まる)。
///
/// # 契約
/// - 後: `count` を `bytes` だけ増やす (上限で止まる) @test(a_tallied_host_runs_the_same_as_the_bare_host)
pub(super) fn add(count: &mut u64, bytes: usize) {
    *count = count.saturating_add(u64::clamped(bytes));
}
