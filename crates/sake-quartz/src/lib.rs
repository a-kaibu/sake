//! DirectShow: MIDI の音楽 ([`music`]) を鳴らすフィルタグラフ ([`graph`]) と、動画の復号 ([`movie`])。
//!
//! ゲームの見るフィルタグラフは、ゲストの中で動く quartz.dll (guest/crt/quartz.c) が作り、音楽と復号だけをここへ頼む。quartz.dll が直に
//! 出す関数は sake のゲストに現れていない。返す値は Windows 実機の出力 (guest/comgraph.golden・graphmidi.golden) で確かめる。

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
pub mod graph;
pub mod host;
mod movie;
mod music;
mod notices;
mod events;
mod needs;
mod playback;
mod score;

use sake_user32::desk::Desk;
use sake_save::Save;
use sake_ordered::BTreeMap;
use sake::host::SoundStream;

use kome::{ObjectId, ProcessId, ThreadId};

use sake::end::End;
use sake::win::ctx::DllState as _;
use sake::win::leaf::{Hooks, Loans, Reads, Waits, enter};
use sake::win::ole32::shared::SharedObjects;
use sake::win::state;

/// quartz.dll の状態。
#[derive(Debug, Default, Save)]
pub struct Quartz {
    /// フィルタグラフ。
    #[save(1)]
    graphs: SharedObjects<graph::Face, music::Graph>,
    /// 読み込んだ音楽。
    #[save(2)]
    songs: music::Songs,
    /// 音楽の終わりを待っているスレッド。
    #[save(3)]
    waiting: BTreeMap<ThreadId, music::Waiting>,
    /// 開いた動画。
    #[save(4)]
    movies: movie::Movies,
    /// フィルタグラフの出来事の列 (音楽の流れごと)。
    #[save(5, absent = BTreeMap::new())]
    notices: BTreeMap<SoundStream, notices::Notices>,
    /// メッセージを投函するスレッドごとの、フィルタグラフのポインタと起こす印。
    #[save(6, absent = BTreeMap::new())]
    services: BTreeMap<ThreadId, (u32, ObjectId)>,
}

sake::win::leaf::leaf!(Quartz, Quartz, over Desk, reads READS, interfaces &graph::INTERFACES, hooks Hooks { waits: Some(WAITS), serve: Some(events::service), ..Hooks::NONE });

/// 音楽のファイルの読み込みの続き。
const READS: Reads = Reads {
    settled: |loans, process, at, finished| music::settled(&mut enter(loans, process, at)?, finished),
    resumed: None,
    forget: |loans, win, io| {
        borrowed(loans, win.process())?.forget_read(io);
        Ok(())
    },
};

/// 音楽の終わりの待ちの続き。
const WAITS: Waits = Waits {
    woken: |loans, process, at, _| music::woken(&mut enter(loans, process, at)?),
    forget: |loans, win, thread| {
        borrowed(loans, win.process())?.waiting.remove(&thread);
        Ok(())
    },
};

/// プロセス `process` の quartz の状態。
fn borrowed<'l>(loans: &'l mut Loans<'_>, process: ProcessId) -> Result<&'l mut Quartz, End> {
    Quartz::lend(loans, process).map(|(quartz, _, _)| quartz).ok_or(state("quartz の状態"))
}

/// この DLL の関数の表。Windows の関数はゲストの quartz.dll が持つ。
static TABLES: &[&[sake::win::api::Api]] = &[];

impl sake::win::ctx::SetsLastError for Quartz {}
