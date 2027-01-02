//! Linux の epoll の、見張る物の表と起きた物の列 (`fs/eventpoll.c`)。何が起きているかは呼ぶ側が調べる。

use sake_ordered::BTreeMap;
use std::collections::VecDeque;

/// `EPOLLEXCLUSIVE`・`EPOLLWAKEUP`・`EPOLLONESHOT`・`EPOLLET` (起きたことでない旗)。
const PRIVATE: u32 = 1 << 28 | 1 << 29 | 1 << 30 | 1 << 31;
const ONESHOT: u32 = 1 << 30;
const EDGE: u32 = 1 << 31;
/// `EPOLLERR` と `EPOLLHUP` (頼まなくても知らせる)。
const ALWAYS: u32 = 0x8 | 0x10;

/// 開いたものを起こした側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// 読む側。
    Read,
    /// 書く側。
    Write,
    /// 両方 (一つの口で読み書きするもの)。
    Both,
    /// 呼ぶ側の持つ口 (標準の入出力)。番号は開いたものの番号と別に数える。
    Outside,
}

impl Side {
    const fn meets(self, other: Side) -> bool {
        match (self, other) {
            (Side::Outside, Side::Outside) | (Side::Read | Side::Both, Side::Read | Side::Both) | (Side::Write | Side::Both, Side::Write | Side::Both) => true,
            (Side::Outside, Side::Read | Side::Write | Side::Both) | (Side::Read | Side::Write | Side::Both, Side::Outside) | (Side::Read, Side::Write) | (Side::Write, Side::Read) => false,
        }
    }
}

/// 見張る物の名前: 開いたものと、登録した記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Key {
    pub(crate) description: u64,
    pub(crate) fd: i32,
}

/// 起こす物 (パイプや数える口の番号と、その側)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) object: u64,
    pub(crate) side: Side,
}

/// 頼まれた、起きたことと旗と、そのまま返す値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interest {
    /// `EPOLL*` の旗。
    pub events: u32,
    /// 呼んだ側の値。
    pub data: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Item {
    source: Source,
    interest: Interest,
    /// 登録した順。
    added: u64,
    queued: bool,
    stirred: Stirring,
}

/// 前に調べた後の起こされ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stirring {
    Not,
    /// 一度だけ、この旗で。
    Once(u32),
    Again,
}

/// 一つの epoll の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Interests {
    items: BTreeMap<Key, Item>,
    ready: VecDeque<Key>,
    added: u64,
}

impl Interests {
    /// `key` を登録しているか。
    pub(crate) fn holds(&self, key: Key) -> bool {
        self.items.contains_key(&key)
    }

    /// `key` を登録するか、頼みを替える。今 `now` が起きていれば列に入れる。
    pub(crate) fn set(&mut self, key: Key, source: Source, Interest { events, data }: Interest, now: u32) {
        let interest = Interest { events: events | ALWAYS, data };
        let (added, queued, stirred) = if let Some(item) = self.items.get(&key) {
            (item.added, item.queued, item.stirred)
        } else {
            self.added = self.added.wrapping_add(1);
            (self.added, false, Stirring::Not)
        };
        let wakes = now & interest.events & !PRIVATE != 0 && !queued;
        self.items.insert(key, Item { source, interest, added, queued: queued || wakes, stirred });
        if wakes {
            self.ready.push_back(key);
        }
    }

    /// `source` を見張る登録の、頼まれた旗の和。登録が無ければ `None`。
    pub(crate) fn asked(&self, source: Source) -> Option<u32> {
        let mut all = None;
        for item in self.items.values() {
            if item.source == source {
                all = match all {
                    Some(events) => Some(events | item.interest.events),
                    None => Some(item.interest.events),
                };
            }
        }
        all
    }

    /// 見張っている開いたもの。
    pub(crate) fn descriptions(&self) -> impl Iterator<Item = u64> + '_ {
        self.items.keys().map(|key| key.description)
    }

    /// `key` の登録を解く。
    pub(crate) fn remove(&mut self, key: Key) {
        self.items.remove(&key);
        self.ready.retain(|queued| *queued != key);
    }

    /// 閉じられた開いたもの `description` の登録を全て解く。
    pub(crate) fn forget(&mut self, description: u64) {
        self.items.retain(|key, _| key.description != description);
        self.ready.retain(|key| key.description != description);
    }

    /// `from` が `bits` で起こした。新しく登録した物から順に、列の後ろへ入れる (Linux の待ちの列は先頭へ足す)。
    pub(crate) fn wake(&mut self, from: Source, bits: u32) {
        let mut woken: Vec<(u64, Key)> = Vec::new();
        for (key, item) in &mut self.items {
            if item.source.object != from.object || !item.source.side.meets(from.side) || item.interest.events & bits & !PRIVATE == 0 {
                continue;
            }
            item.stirred = match item.stirred {
                Stirring::Not => Stirring::Once(bits),
                Stirring::Once(_) | Stirring::Again => Stirring::Again,
            };
            if !item.queued {
                woken.push((item.added, *key));
            }
        }
        woken.sort_unstable_by(|first, second| second.cmp(first));
        for (_, key) in woken {
            if let Some(item) = self.items.get_mut(&key) {
                item.queued = true;
                self.ready.push_back(key);
            }
        }
    }

    /// 起こされた物を全て列から取り出し、値と、一度だけ起こされたならその旗を返す。
    pub(crate) fn stirred(&mut self) -> Vec<(u64, Option<u32>)> {
        let mut told = Vec::new();
        while let Some(key) = self.ready.pop_front() {
            let Some(item) = self.items.get_mut(&key) else { continue };
            item.queued = false;
            let once = match std::mem::replace(&mut item.stirred, Stirring::Not) {
                Stirring::Once(bits) => Some(bits),
                Stirring::Not | Stirring::Again => None,
            };
            told.push((item.interest.data, once));
        }
        told
    }

    /// 列の中に、今 `now` が何か起きている物があるか (epoll の記述子が読めるか)。
    pub(crate) fn pending<F: Fn(Key) -> u32>(&self, now: F) -> bool {
        for key in &self.ready {
            if let Some(item) = self.items.get(key)
                && now(*key) & item.interest.events & !PRIVATE != 0
            {
                return true;
            }
        }
        false
    }

    /// 列の先頭から、起きている物を `most` 個まで取り出す。`EPOLLET` でも `EPOLLONESHOT` でもない物は列の後ろへ戻る。
    pub(crate) fn harvest<F: Fn(Key) -> u32>(&mut self, most: usize, now: F) -> Vec<Interest> {
        let (mut told, mut again) = (Vec::new(), Vec::new());
        let mut left = self.ready.len();
        while told.len() < most && left > 0 {
            left = left.saturating_sub(1);
            let Some(key) = self.ready.pop_front() else { break };
            let Some(item) = self.items.get_mut(&key) else { continue };
            item.queued = false;
            let happened = now(key) & item.interest.events & !PRIVATE;
            if happened == 0 {
                continue;
            }
            told.push(Interest { events: happened, data: item.interest.data });
            if item.interest.events & ONESHOT != 0 {
                item.interest.events &= PRIVATE;
            } else if item.interest.events & EDGE == 0 {
                item.queued = true;
                again.push(key);
            }
        }
        self.ready.extend(again);
        told
    }
}

#[cfg(test)]
mod tests;
