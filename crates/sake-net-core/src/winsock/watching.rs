//! 通信の表を見て、ソケットごとの network event の記録 ([`super::network`]) を進める所。
//!
//! 表を変えた後は必ず [`Machine::observe`] を呼ぶ。合図とイベントの保持は kome の持ち主が行うので、[`Effect`] に並べる。

use kome::TimerId;
use sake_num::{Absent, OrAbsent as _};

use super::network::{Facts, Record, Selection, Taken, Target};
use super::stream::BUFFERED;
use super::Machine;
use crate::inet::Transport;
use crate::sockets::told;

#[cfg(test)]
mod tests;

/// kome の持ち主に頼むこと。並んだ順に行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Effect {
    /// イベントの物を保持する (ハンドルを閉じても、選んでいる間は残る)。
    Retain(Target),
    /// 保持を放す。
    Release(Target),
    /// イベントを立てる。
    Signal(Target),
    /// イベントを下ろす。
    Lower(Target),
    /// 番号のソケットの接続が断られる時刻 `at` (ナノ秒) にイベントを立てるタイマを掛ける。
    Alarm {
        /// ソケットの番号。
        number: u64,
        /// 立てるイベント。
        target: Target,
        /// 時刻。
        at: u64,
    },
    /// タイマを捨てる。
    Cancel(TimerId),
}

/// WSAECONNABORTED。切れた接続の FD_CLOSE のエラー番号 (Windows 実機)。
const ABORTED: u32 = 10053;

/// 頼みを、合図の先と、他の頼みに分ける。
fn split(effects: Vec<Effect>) -> (Vec<Target>, Vec<Effect>) {
    let (mut signals, mut others) = (Vec::new(), Vec::new());
    for effect in effects {
        match effect {
            Effect::Signal(target) => signals.push(target),
            Effect::Retain(_) | Effect::Release(_) | Effect::Lower(_) | Effect::Alarm { .. } | Effect::Cancel(_) => others.push(effect),
        }
    }
    (signals, others)
}

impl<O: Copy + Ord> Machine<O> {
    /// 番号 `number` のソケットを見て分かること。
    fn facts(&self, number: u64, now: u64) -> Facts {
        let listening = self.queues.get(&number);
        let joined = self.sides.get(&number);
        let cut = joined.is_some_and(super::stream::Side::broken) || (joined.is_some() && self.streams.broken(number));
        let waiting = match (listening, joined) {
            (Some(queue), _) => queue.len(),
            (None, Some(_)) => self.streams.waiting(number),
            (None, None) => self.mailboxes.get(&number).map(super::datagram::Mailbox::waiting).absent(Absent::NotFound, 0),
        };
        let writable = self.datagrams.contains(&number)
            || (joined.is_some() && !cut && self.streams.peer(number).is_none_or(|peer| self.streams.waiting(peer) < BUFFERED));
        let failed = self.refusals.get(&number).filter(|&&at| now >= at).map(|_| {
            let reason = self.reasons.get(&number).copied().absent(Absent::NotFound, super::stream::Failure::Refused);
            told(reason).number()
        });
        let connected = if joined.is_some() { Some(0) } else { failed };
        let closed = if cut { Some(ABORTED) } else { (joined.is_some() && self.streams.over(number)).then_some(0) };
        Facts { waiting, listening: listening.is_some(), writable, connected, closed }
    }

    /// 番号 `number` の記録を進めて、合図と、断られる時刻のタイマを頼む。
    fn observe_one(&mut self, number: u64, now: u64) {
        let facts = self.facts(number, now);
        let record = self.records.entry(number).or_default();
        if let Some(target) = record.observe(facts) {
            self.effects.push(Effect::Signal(target));
        }
        let waiting_for = record.selection().filter(|selection| record.dialing() && selection.mask & super::network::Kind::Connect.bit() != 0);
        let refused_at = self.refusals.get(&number).copied().filter(|&at| now < at);
        if let (Some(selection), Some(at)) = (waiting_for, refused_at)
            && !self.alarms.contains_key(&number)
        {
            self.alarms.insert(number, None);
            self.effects.push(Effect::Alarm { number, target: selection.target, at });
        }
    }

    /// 全てのソケットを時刻 `now` に見て、起きたことを記録する。
    pub fn observe(&mut self, now: u64) {
        self.clock = self.clock.max(now);
        let numbers: Vec<u64> = self.numbers.values().copied().collect();
        for number in numbers {
            self.observe_one(number, now);
        }
    }

    /// `WSAEventSelect`: ソケット `owner` の選び方を替える。
    pub fn event_select(&mut self, owner: O, transport: Transport, selection: Option<Selection>, now: u64) {
        let number = self.numbered(owner);
        if transport == Transport::Datagram {
            self.datagrams.insert(number);
        }
        self.observe_one(number, now);
        let record = self.records.entry(number).or_default();
        let old = record.selection();
        let signal = record.select(selection);
        if let Some(new) = selection {
            self.effects.push(Effect::Retain(new.target));
        }
        if let Some(old) = old {
            self.effects.push(Effect::Release(old.target));
        }
        if let Some(target) = signal {
            self.effects.push(Effect::Signal(target));
        }
        // 新しい選び方で、断られる時刻のタイマを掛け直す。
        self.disarm(number);
        self.observe_one(number, now);
    }

    /// ソケット `owner` が `WSAEventSelect` で種類を選んでいるか。
    #[must_use]
    pub fn event_selected(&self, owner: O) -> bool {
        let record = self.numbers.get(&owner).and_then(|number| self.records.get(number));
        record.and_then(Record::selection).is_some()
    }

    /// `WSAEnumNetworkEvents`: ソケット `owner` の選んでいる種類の記録を取り出す。
    pub fn event_take(&mut self, owner: O, now: u64) -> Taken {
        let number = self.numbered(owner);
        self.observe_one(number, now);
        self.records.entry(number).or_default().take()
    }

    /// `recv`・`recvfrom` が読んだ後。
    pub fn event_read(&mut self, owner: O) {
        let Some(&number) = self.numbers.get(&owner) else { return };
        let left = self.facts(number, 0).waiting;
        if let Some(target) = self.records.entry(number).or_default().read(left) {
            self.effects.push(Effect::Signal(target));
        }
    }

    /// `send` が WSAEWOULDBLOCK を返した後。
    pub fn event_blocked(&mut self, owner: O) {
        if let Some(&number) = self.numbers.get(&owner) {
            self.records.entry(number).or_default().blocked();
        }
    }

    /// 待ち受け `listener` の接続を、ソケット `child` が受け付けた後。`child` は選び方を引き継ぐ。
    pub fn event_accepted(&mut self, listener: O, child: O, now: u64) {
        let Some(&number) = self.numbers.get(&listener) else { return };
        let left = self.facts(number, now).waiting;
        let record = self.records.entry(number).or_default();
        let signal = record.accepted(left);
        let inherited = record.child();
        if let Some(target) = signal {
            self.effects.push(Effect::Signal(target));
        }
        if let Some(selection) = inherited.selection() {
            self.effects.push(Effect::Retain(selection.target));
        }
        let child = self.numbered(child);
        self.records.insert(child, inherited);
        self.observe_one(child, now);
    }

    /// 番号 `number` のタイマがあれば捨てる。
    fn disarm(&mut self, number: u64) {
        if let Some(Some(timer)) = self.alarms.remove(&number) {
            self.effects.push(Effect::Cancel(timer));
        }
    }

    /// 閉じたソケットの番号 `number` の記録を捨てる。
    pub(super) fn event_closed(&mut self, number: u64) {
        self.disarm(number);
        self.datagrams.remove(&number);
        if let Some(selection) = self.records.remove(&number).and_then(|record| record.selection()) {
            self.effects.push(Effect::Release(selection.target));
        }
    }

    /// 終わったプロセスの保持は kome が放すので、その頼みを捨てる。
    pub fn event_ended(&mut self, process: kome::ProcessId) {
        self.effects.retain(|effect| !matches!(effect, Effect::Release(target) | Effect::Retain(target) | Effect::Signal(target) | Effect::Lower(target) if target.process == process));
    }

    /// `WSAEnumNetworkEvents` のイベントを下ろす。
    pub fn event_lower(&mut self, target: Target) {
        self.effects.push(Effect::Lower(target));
    }

    /// 頼んだタイマ `timer` を覚える。番号のソケットが閉じていれば、捨てる頼みを並べる。
    pub fn event_alarmed(&mut self, number: u64, timer: TimerId) {
        match self.alarms.get_mut(&number) {
            Some(slot) => *slot = Some(timer),
            None => self.effects.push(Effect::Cancel(timer)),
        }
    }

    /// 表を変えた後、記録を進めて、合図だけを取り出す (他の頼みは残る)。
    pub fn take_signals(&mut self) -> Vec<Target> {
        self.observe(self.clock);
        let (signals, others) = split(self.take_effects());
        self.effects = others;
        signals
    }

    /// 並んだ頼みを取り出す。
    pub fn take_effects(&mut self) -> Vec<Effect> {
        core::mem::take(&mut self.effects)
    }
}
