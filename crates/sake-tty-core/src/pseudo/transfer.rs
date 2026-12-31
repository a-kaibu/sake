//! 開き閉じと読み書き。

use super::{
    Control, End, Local, Opener, Pseudo, Refused, Readiness, Signaled, Stall, Urgency, Wait, INPUT_LIMIT, OUTPUT_LIMIT, FLUSHED_INPUT, FLUSHED_OUTPUT, STARTED, STOPPED,
};

impl Pseudo {
    /// 従属側を開く。
    ///
    /// # 契約
    /// - 後: 開いた数が増える @test(sake-tty-core pseudo::tests::the_ends_open_and_close_like_linux)
    pub const fn open_slave(&mut self, opener: Opener) -> Result<(), Refused> {
        if self.locked || !self.master {
            return Err(Refused::Closed);
        }
        if self.exclusive(End::Slave) && matches!(opener, Opener::Ordinary) {
            return Err(Refused::Exclusive);
        }
        self.slaves = self.slaves.saturating_add(1);
        self.abandoned = false;
        Ok(())
    }

    /// `end` の開いたものを一つ閉じる。端末がもう要らなければ `true`。
    ///
    /// # 契約
    /// - 後: 元側を閉じると、従属側は切れる。両側が閉じたら要らない @test(sake-tty-core pseudo::tests::the_ends_open_and_close_like_linux)
    pub const fn close(&mut self, end: End) -> bool {
        match end {
            End::Master => self.master = false,
            End::Slave => {
                self.slaves = self.slaves.saturating_sub(1);
                self.abandoned = self.slaves == 0;
            }
        }
        !self.master && self.slaves == 0
    }

    /// 元側が開いているか。閉じていれば、従属側の端末は切れている (hangup)。
    #[must_use]
    pub const fn connected(&self) -> bool {
        self.master
    }

    /// 元側が `room` バイトまで読む。
    ///
    /// # 契約
    /// - 拒む: 読むものが無ければ `Stall::Wait`、従属側が全て閉じていれば `Stall::Broken`
    /// - 後: 従属側の書いたものとこだま。パケットモードなら先頭に状態の字 @test(sake-tty-core pseudo::tests::the_ends_open_and_close_like_linux)
    pub fn master_read(&mut self, room: usize) -> Result<Vec<u8>, Stall> {
        if room == 0 {
            return Ok(Vec::new());
        }
        if let Some(status) = self.packet.filter(|&status| status != 0) {
            self.packet = Some(0);
            return Ok(vec![status]);
        }
        let prefix = usize::from(self.packet.is_some());
        let data = self.discipline.take_output(room.saturating_sub(prefix));
        match data {
            Some(data) => Ok(if self.packet.is_some() { [&[0][..], &data].concat() } else { data }),
            // (パケットモードで 1 バイトだけ読むと、状態の字 0 だけ)
            None if prefix == room && !self.discipline.output.is_empty() => Ok(vec![0]),
            None if self.abandoned => Err(Stall::Broken),
            None => Err(Stall::Wait),
        }
    }

    /// 元側が `bytes` を打つ。受け取った数と、起きたシグナル。
    ///
    /// # 契約
    /// - 拒む: 置き場が一杯か、`TCOOFF` で止めていれば `Stall::Wait`
    /// - 後: 受け取った分は行の扱いを通る @test(sake-tty-core pseudo::tests::the_ends_open_and_close_like_linux)
    pub fn master_write(&mut self, bytes: &[u8]) -> Result<(usize, Vec<Signaled>), Stall> {
        if self.master_stopped {
            return Err(Stall::Wait);
        }
        let mut taken = 0_usize;
        let mut signals = Vec::new();
        for &byte in bytes {
            if self.full() {
                break;
            }
            signals.extend(self.typed(byte));
            taken = taken.saturating_add(1);
        }
        if taken == 0 && !bytes.is_empty() { Err(Stall::Wait) } else { Ok((taken, signals)) }
    }

    /// 打たれた字をもう置けないか。行単位の入力では、読める行が無ければ受け続ける (長すぎる行は捨てる)。
    fn full(&self) -> bool {
        let held = if self.termios.local(Local::CANONICAL) { self.discipline.readable() } else { self.discipline.pending() };
        held >= INPUT_LIMIT || self.discipline.output.len() >= OUTPUT_LIMIT
    }

    /// 打たれた一字。流れの制御とシグナルの知らせも覚える。
    pub(super) fn typed(&mut self, byte: u8) -> Option<Signaled> {
        let stopped = self.discipline.stopped();
        let signaled = self.discipline.receive(&self.termios, byte);
        if signaled.is_some() && !self.termios.local(Local::NO_FLUSH) {
            self.note(FLUSHED_INPUT | FLUSHED_OUTPUT, 0);
        }
        self.note_flow(stopped);
        signaled
    }

    /// 非行単位の入力で、待たずに返すのに要る長さ。
    fn needed(&self, room: usize) -> usize {
        if self.termios.character(Control::Time) == 0 { usize::from(self.termios.character(Control::Minimum)).min(room) } else { 1 }
    }

    /// 従属側の読みが待つ時間。限りが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 非行単位の入力で `VTIME` が 0 でないときだけ @test(sake-tty-core pseudo::tests::raw_reads_follow_the_minimum_and_the_time)
    #[must_use]
    pub fn patience(&self) -> Option<Wait> {
        let time = self.termios.character(Control::Time);
        if self.termios.local(Local::CANONICAL) || time == 0 {
            return None;
        }
        Some(if self.termios.character(Control::Minimum) == 0 { Wait::FromStart(time) } else { Wait::BetweenBytes(time) })
    }

    /// 従属側が `room` バイトまで読む。元側が閉じていれば、終わり (空)。
    ///
    /// # 契約
    /// - 拒む: まだ返せなければ `Stall::Wait`
    /// - 後: 行単位の入力なら一行まで、他は `VMIN` と `VTIME` の通り @test(sake-tty-core pseudo::tests::raw_reads_follow_the_minimum_and_the_time)
    pub fn slave_read(&mut self, room: usize, urgency: Urgency) -> Result<Vec<u8>, Stall> {
        if !self.master || room == 0 {
            return Ok(Vec::new());
        }
        if !self.termios.local(Local::CANONICAL) {
            let minimum = self.termios.character(Control::Minimum);
            let available = self.discipline.readable();
            let enough = match urgency {
                Urgency::Nonblocking | Urgency::Expired => available > 0,
                Urgency::Waiting => available >= self.needed(room).max(1),
            };
            let poll = minimum == 0 && (self.termios.character(Control::Time) == 0 || urgency == Urgency::Expired);
            if !enough {
                return if poll { Ok(Vec::new()) } else { Err(Stall::Wait) };
            }
        }
        self.discipline.read(&self.termios, room).ok_or(Stall::Wait)
    }

    /// 従属側が `bytes` を書く。受け取った数。
    ///
    /// # 契約
    /// - 拒む: 出力を止めているか一杯なら `Stall::Wait`、元側が閉じていれば `Stall::Broken`
    /// - 後: 受け取った分は加工して元側が読める @test(sake-tty-core pseudo::tests::the_ends_open_and_close_like_linux)
    pub fn slave_write(&mut self, bytes: &[u8]) -> Result<usize, Stall> {
        if !self.master {
            return Err(Stall::Broken);
        }
        let taken = self.discipline.write(&self.termios, bytes);
        if taken == 0 && !bytes.is_empty() { Err(Stall::Wait) } else { Ok(taken) }
    }

    /// `end` の `poll` の様子。
    ///
    /// # 契約
    /// - 後: 読みが待たないなら `readable` @test(sake-tty-core pseudo::tests::readiness_agrees_with_reading)
    #[must_use]
    pub fn ready(&self, end: End) -> Readiness {
        match end {
            End::Master => {
                let urgent = self.packet.is_some_and(|status| status != 0);
                Readiness { readable: urgent || !self.discipline.output.is_empty(), writable: !self.master_stopped && !self.full(), hung_up: self.abandoned, error: false, urgent }
            }
            End::Slave if !self.master => Readiness { readable: true, writable: true, hung_up: true, error: true, urgent: false },
            End::Slave => {
                let available = self.discipline.readable();
                let readable = if self.termios.local(Local::CANONICAL) { !self.discipline.ready.is_empty() } else { available >= self.needed(usize::MAX).max(1) };
                Readiness { readable, writable: !self.discipline.stopped() && self.discipline.output.len() < OUTPUT_LIMIT, hung_up: false, error: false, urgent: false }
            }
        }
    }

    /// `end` の `FIONREAD`: 待たずに読める長さ。
    ///
    /// # 契約
    /// - 後: 行単位の入力の従属側は、できた行の長さだけ @test(sake-tty-core pseudo::tests::readiness_agrees_with_reading)
    #[must_use]
    pub fn queued(&self, end: End) -> usize {
        match end {
            End::Master => self.discipline.output.len(),
            End::Slave => self.discipline.readable(),
        }
    }

    /// 出力の止まり方が `before` から変わったら、パケットの状態に覚える。
    pub(super) fn note_flow(&mut self, before: bool) {
        match (before, self.discipline.stopped()) {
            (false, true) => self.note(STOPPED, STARTED),
            (true, false) => self.note(STARTED, STOPPED),
            (false, false) | (true, true) => {}
        }
    }

    /// パケットの状態の旗を `set` だけ立て、`clear` を下ろす。
    pub(super) fn note(&mut self, set: u8, clear: u8) {
        self.packet = self.packet.map(|status| (status & !clear) | set);
    }
}
