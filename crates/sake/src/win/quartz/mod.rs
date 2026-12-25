//! DirectShow: MIDI の音楽 ([`music`]) を鳴らすフィルタグラフ ([`graph`]) と、動画の復号 ([`movie`])。
//!
//! ゲームの見るフィルタグラフは、ゲストの中で動く quartz.dll (guest/crt/quartz.c) が作り、音楽と復号だけをここへ頼む。quartz.dll が直に
//! 出す関数は sake のゲストに現れていない。返す値は Windows 実機の出力 (guest/comgraph.golden・graphmidi.golden) で確かめる。

pub mod cases;
pub mod graph;
pub mod host;
mod movie;
mod music;
mod needs;
mod playback;
mod score;
mod stream;

use std::collections::BTreeMap;

use kome::{ProcessId, ThreadId};

use crate::end::End;
use crate::win::ctx::DllState as _;
use crate::win::leaf::{Hooks, Loans, Reads, Waits, enter};
use crate::win::ole32::shared::SharedObjects;
use crate::win::state;

/// quartz.dll の状態。
#[derive(Debug, Default)]
pub struct Quartz {
    /// フィルタグラフ。
    graphs: SharedObjects<graph::Face, music::Graph>,
    /// 読み込んだ音楽。
    songs: music::Songs,
    /// 音楽の終わりを待っているスレッド。
    waiting: BTreeMap<ThreadId, music::Waiting>,
    /// 開いた動画。
    movies: movie::Movies,
}

crate::win::leaf::leaf!(Quartz, Quartz, reads READS, hooks Hooks { waits: Some(WAITS), ..Hooks::NONE });

/// 音楽のファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| music::settled(&mut enter(loans, process, at)?, finished),
    forget: |loans, process, io| {
        borrowed(loans, process)?.forget_read(io);
        Ok(())
    },
};

/// 音楽の終わりの待ちの続き。
const WAITS: Waits = Waits {
    woken: |loans, process, at| music::woken(&mut enter(loans, process, at)?),
    forget: |loans, process, thread| {
        borrowed(loans, process)?.waiting.remove(&thread);
        Ok(())
    },
};

/// プロセス `process` の quartz の状態。
fn borrowed<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Result<&'l mut Quartz, End> {
    Quartz::lend(loans, process).map(|(quartz, _)| quartz).ok_or(state("quartz の状態"))
}

/// この DLL の関数の表。Windows の関数はゲストの quartz.dll が持つ。
static TABLES: [&[crate::win::api::Api]; 0] = [];

impl crate::win::ctx::SetsLastError for Quartz {}
