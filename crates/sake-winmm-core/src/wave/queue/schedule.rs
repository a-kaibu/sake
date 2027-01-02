//! 送ったバッファを鳴らす順に並べる。WHDR_BEGINLOOP のバッファから WHDR_ENDLOOP のバッファまでを dwLoops 回
//! 鳴らす (0 と 1 は一回)。繰り返しに残りがある間の WHDR_BEGINLOOP は見ない。バッファは、繰り返しで
//! 戻らないと決まるまで返らない (guest/waveloop.golden)。

use std::collections::VecDeque;

use sake_num::Clamped as _;
use sake_save::Save;

use super::{Buffer, Headers, Played};

/// バッファの繰り返しの指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Looping {
    /// WHDR_BEGINLOOP。
    pub begin: bool,
    /// WHDR_ENDLOOP。
    pub end: bool,
    /// dwLoops (繰り返しの始まりのバッファのものを使う)。
    pub count: u32,
}

/// 列の一つのバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Entry {
    header: u32,
    data: u32,
    len: u32,
    looping: Looping,
    /// 最後に並べた区間の終わりの位置 (並べていなければ `None`)。
    last_end: Option<u64>,
}

/// 並べた区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Segment {
    data: u32,
    start: u64,
    end: u64,
}

/// 入っている繰り返し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Loop {
    /// 始まりのバッファの、列の中の番目。
    start: usize,
    /// 始まりへ戻る残りの回数。
    left: u32,
    /// 今の回の始まりの位置。
    since: u64,
}

/// 送ったバッファと、鳴らす順に並べた区間。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Schedule {
    queue: VecDeque<Entry>,
    segments: VecDeque<Segment>,
    /// 次に並べるバッファの番目。
    cursor: usize,
    repeat: Option<Loop>,
    /// 最後に並べたのが WHDR_ENDLOOP のバッファで、戻るかをまだ決めていない。
    closing: bool,
    /// 並べた区間の終わりの位置。
    end: u64,
}

impl Schedule {
    pub(super) const fn new() -> Self {
        Self { queue: VecDeque::new(), segments: VecDeque::new(), cursor: 0, repeat: None, closing: false, end: 0 }
    }

    pub(super) const fn end(&self) -> u64 {
        self.end
    }

    pub(super) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub(super) fn holds(&self, header: u32) -> bool {
        self.queue.iter().any(|entry| entry.header == header)
    }

    pub(super) fn write(&mut self, Buffer { header, data, len, looping }: Buffer) {
        self.queue.push_back(Entry { header, data, len, looping, last_end: None });
    }

    /// 繰り返しに残りがあるか。
    fn repeating(&self) -> bool {
        self.repeat.is_some_and(|repeat| repeat.left > 0)
    }

    /// 番目 `index` の WHDR_BEGINLOOP から新しい繰り返しに入るか。繰り返しに残りがある間は入らず、戻ってきた
    /// 始まりのバッファは今の繰り返しのまま。
    fn enters(&self, index: usize) -> bool {
        self.repeat.is_none_or(|repeat| repeat.left == 0 && repeat.start != index)
    }

    /// 次に並べるのが、いつ決めたかで変わるもの (繰り返しで戻るか、繰り返しに入る) か。
    pub(super) fn undecided(&self) -> bool {
        if self.closing {
            self.repeating()
        } else {
            self.enters(self.cursor) && self.queue.get(self.cursor).is_some_and(|entry| entry.looping.begin)
        }
    }

    /// 装置が位置 `ahead` まで取り込むときの区間を並べる。繰り返しと関わらないバッファは先まで並べる。
    pub(super) fn extend(&mut self, ahead: u64) {
        while (ahead > self.end || !self.undecided()) && self.step() {}
    }

    /// 長さの無い回を、終わらない回数だけ繰り返しているか。回数が決まっていれば、並べるうちに回り終える。
    fn spinning(&self) -> bool {
        self.repeat.is_some_and(|repeat| repeat.left >= u32::MAX.saturating_sub(1) && repeat.since == self.end)
    }

    /// 次の一つを並べるか、戻るかを決める。することが無ければ `false`。
    fn step(&mut self) -> bool {
        if self.closing {
            // 長さの無い回の回数が最大なら、装置はそこから先へ進まない (guest/waveloop.golden の empty.endless)。
            if self.spinning() {
                return false;
            }
            self.closing = false;
            // 残りがあれば始まりへ戻り、無ければ繰り返しを出る。
            if let Some(repeat) = self.repeat.take()
                && repeat.left > 0
            {
                self.cursor = repeat.start;
                self.repeat = Some(Loop { start: repeat.start, left: repeat.left.saturating_sub(1), since: self.end });
            }
            return true;
        }
        let enters = self.enters(self.cursor);
        let Some(entry) = self.queue.get_mut(self.cursor) else { return false };
        if entry.looping.begin && enters {
            self.repeat = Some(Loop { start: self.cursor, left: entry.looping.count.saturating_sub(1), since: self.end });
        }
        let start = self.end;
        self.end = start.saturating_add(u64::from(entry.len));
        entry.last_end = Some(self.end);
        if self.end > start {
            self.segments.push_back(Segment { data: entry.data, start, end: self.end });
        }
        self.closing = entry.looping.end;
        self.cursor = self.cursor.saturating_add(1);
        true
    }

    /// 位置 `from` から `to` までに鳴らした区間: (サンプルのアドレス、長さ)。鳴らし終えた区間は忘れる。
    pub(super) fn played(&mut self, from: u64, to: u64) -> Played {
        let mut played = Played::new();
        for segment in &self.segments {
            let begin = segment.start.max(from);
            let end = segment.end.min(to);
            if begin < end {
                let offset = u32::clamped(begin.saturating_sub(segment.start));
                played.push((segment.data.wrapping_add(offset), u32::clamped(end.saturating_sub(begin))));
            }
        }
        while self.segments.front().is_some_and(|segment| segment.end <= to) {
            self.segments.pop_front();
        }
        played
    }

    /// 列の頭のバッファが返る位置。並べていないか、繰り返しで戻るなら `None`。
    pub(super) fn next_return(&self) -> Option<u64> {
        let replayed = self.repeat.is_some_and(|repeat| repeat.left > 0 && repeat.start == 0);
        if replayed || self.cursor == 0 {
            return None;
        }
        self.queue.front().and_then(|entry| entry.last_end)
    }

    /// 位置 `position` までに返るバッファを列から外す。
    pub(super) fn returned(&mut self, position: u64) -> Headers {
        let mut done = Headers::new();
        while self.next_return().is_some_and(|at| at <= position) {
            let Some(entry) = self.queue.pop_front() else { break };
            done.push(entry.header);
            self.cursor = self.cursor.saturating_sub(1);
            self.repeat = self.repeat.map(|repeat| Loop { start: repeat.start.saturating_sub(1), ..repeat });
        }
        done
    }

    pub(super) const fn break_loop(&mut self) {
        if let Some(repeat) = self.repeat {
            self.repeat = Some(Loop { left: 0, ..repeat });
        }
    }

    /// 全てのバッファを返して、始めに戻す。
    pub(super) fn clear(&mut self) -> Headers {
        let done = self.queue.drain(..).map(|entry| entry.header).collect();
        // 区間と列の置き場は、次の送信に残す。
        self.segments.clear();
        self.cursor = 0;
        self.repeat = None;
        self.closing = false;
        self.end = 0;
        done
    }
}
