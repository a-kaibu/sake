//! 突き合わせる小さな模型の型。

use crate::script::Action;
use crate::script::ENDLESS;
use proptest::prelude::*;
use sake_xaudio2_core::engine::{Engine, Time};
use sake_xaudio2_core::format::{Format, Verdict, Wave};
use sake_xaudio2_core::units::Channels;
use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU32;

/// 模型の、声への変更。
#[derive(Clone, Copy, Debug)]
pub(super) enum Op {
    Start,
    Stop,
    Exit,
    Flush,
    Mark,
    Join,
    Gain(u32, f32),
    Nothing,
}

/// 模型の、待っているバッファ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Waiting {
    pub(super) context: u32,
    pub(super) frames: u32,
    pub(super) loops: u32,
    pub(super) at: u32,
    pub(super) begun: bool,
    pub(super) last: bool,
    pub(super) value: f32,
}

impl Waiting {
    /// まだ使っていない標本の数。
    pub(super) fn rest(&self) -> u32 {
        if self.loops == ENDLESS { u32::MAX } else { self.frames.saturating_sub(self.at).saturating_add(self.frames.saturating_mul(self.loops)) }
    }
}

/// 模型のソース声。
#[derive(Clone, Debug, Default)]
pub(super) struct Sounding {
    pub(super) silent: bool,
    pub(super) running: bool,
    pub(super) queue: Vec<Waiting>,
    /// 先頭から数えて、使えるバッファの数。
    pub(super) joined: usize,
}

/// 模型の送り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub(super) to: u32,
    pub(super) matrix: f32,
    pub(super) waiting: Option<f32>,
    pub(super) used: f32,
}

/// 模型の声。
#[derive(Clone, Debug)]
pub(super) struct Modeled {
    pub(super) source: Option<Sounding>,
    /// 混ぜる声の段。
    pub(super) stage: Option<u32>,
    pub(super) links: Vec<Link>,
    pub(super) volume: f32,
    pub(super) level: f32,
}

impl Modeled {
    /// 番を終える: 後から届いた音量を使い始める。
    pub(super) fn settle(&mut self) {
        for link in &mut self.links {
            link.used = link.waiting.take().unwrap_or(link.used);
        }
    }
}

/// 模型のエンジンと、突き合わせる本物。
pub(super) struct Pair {
    pub(super) engine: Engine,
    pub(super) now: Time,
    pub(super) voices: BTreeMap<u32, Modeled>,
    pub(super) made: Vec<u32>,
    pub(super) orders: VecDeque<(u32, Op)>,
    pub(super) deferred: Vec<(NonZeroU32, u32, Op)>,
    pub(super) listeners: Vec<u32>,
    pub(super) halted: bool,
    pub(super) asleep: bool,
    /// 知らせの中で頼むこと。
    pub(super) inside: VecDeque<Action>,
    /// バッファの標本の値 (文脈の番号の順)。
    pub(super) values: Vec<f32>,
    pub(super) passes: u64,
}

/// 単精度 1 チャンネル 48000 Hz。
pub(super) fn mono() -> Option<Format> {
    let wave = Wave { tag: 3, channels: 1, rate: 48_000, average: 192_000, align: 4, bits: 32, extra: 0, wide: None, adpcm: None };
    match wave.verdict() {
        Verdict::Accepted(format) => Some(format),
        Verdict::Refused | Verdict::Compressed(_) => None,
    }
}

pub(super) fn one() -> Option<Channels> {
    Channels::new(1)
}

/// 進められないときの失敗。
pub(super) fn lost(what: &str) -> TestCaseError {
    TestCaseError::fail(what.to_owned())
}
