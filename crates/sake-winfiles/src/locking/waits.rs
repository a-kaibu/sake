//! 錠を待つスレッドの列。

use std::collections::VecDeque;

use kome::{ObjectId, ThreadId};
use sake_kernel32_core::handles::FileKey;
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::files::{Files, Hold, Span};

/// 錠が外れるのを待つスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 待っているスレッド。
    pub thread: ThreadId,
    /// 掛けるハンドル。
    pub key: FileKey,
    /// 掛ける範囲。
    pub span: Span,
    /// 掛け方。
    pub hold: Hold,
}

/// 錠を待つスレッドの列 (並んだ順) と、待つ間に保持している OVERLAPPED のイベント。
#[derive(Debug, Default, Save)]
pub struct LockWaits {
    line: VecDeque<Waiting>,
    events: BTreeMap<ThreadId, ObjectId>,
}

/// 終わったスレッドの待ちの残したもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Left {
    /// 掛けようとしたまま列に残っていたハンドル。
    pub key: Option<FileKey>,
    /// 保持していたイベント。
    pub event: Option<ObjectId>,
}

impl LockWaits {
    /// 列の終わりに並ぶ。`event` は待つ間保持するもの。
    pub fn line_up(&mut self, waiting: Waiting, event: Option<ObjectId>) {
        if let Some(event) = event {
            self.events.insert(waiting.thread, event);
        }
        self.line.push_back(waiting);
    }

    /// 今掛けられる錠を並んだ順に掛け、掛けたものを列から外して返す。
    ///
    /// # 契約
    /// - 後: 並んだ順に、前に掛けたものも踏まえて掛けられる錠を全て `files` に掛け、列から外して返す。他は列に残る @test(freed_locks_go_to_the_waiting_in_line)
    pub fn grant(&mut self, files: &mut Files) -> Vec<Waiting> {
        let mut granted = Vec::new();
        self.line.retain(|waiting| {
            let got = files.lock(waiting.key, waiting.span, waiting.hold);
            if got {
                granted.push(*waiting);
            }
            !got
        });
        granted
    }

    /// 起こされた `thread` の保持の記録を消す (イベントは呼んだ側が放す)。
    pub fn woke(&mut self, thread: ThreadId) {
        self.events.remove(&thread);
    }

    /// 終わったスレッドの待ちを列から外し、残したものを返す。
    ///
    /// # 契約
    /// - 後: `thread` の待ちを列から外し、掛けようとしたハンドルと保持していたイベントを返す @test(an_ended_thread_leaves_the_lock_line)
    pub fn forget(&mut self, thread: ThreadId) -> Left {
        let key = self.line.iter().position(|waiting| waiting.thread == thread).and_then(|at| self.line.remove(at)).map(|waiting| waiting.key);
        Left { key, event: self.events.remove(&thread) }
    }

    /// `key` のハンドルで待っているスレッドがいるか。
    ///
    /// # 契約
    /// - 後: `key` のハンドルの待ちが列にあるか @test(an_ended_thread_leaves_the_lock_line)
    #[must_use]
    pub fn waits_on(&self, key: FileKey) -> bool {
        self.line.iter().any(|waiting| waiting.key == key)
    }
}
