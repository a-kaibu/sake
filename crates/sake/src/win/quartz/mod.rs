//! DirectShow: quartz.dll のフィルタグラフ ([`graph`]) と、それが鳴らす MIDI の音楽 ([`music`])。
//!
//! 作るのは ole32 の `CoCreateInstance` だけで、quartz.dll が直に出す関数は
//! sake のゲストに現れていない。返す値は Windows 実機の出力 (guest/comgraph.golden・graphmidi.golden) で確かめる。

pub mod cases;
pub mod graph;
pub(in crate::win) mod music;
mod needs;
mod playback;
mod score;

use crate::win::ctx::DllState;
use crate::win::ole32::shared::SharedObjects;
use crate::win::{Core, Windows};

/// quartz.dll の状態。
#[derive(Debug, Default)]
pub struct Quartz {
    /// フィルタグラフ。
    graphs: SharedObjects<graph::Face, music::Graph>,
    /// 読み込んだ音楽。
    songs: music::Songs,
}

impl DllState for Quartz {
    fn split(win: &mut Windows) -> (&mut Self, &mut Core) {
        (&mut win.quartz, &mut win.core)
    }

    fn of(win: &Windows) -> &Self {
        &win.quartz
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Quartz`] の [`crate::win::api::Dll::tables`])。win/quartz/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 0] = [];

impl crate::win::ctx::SetsLastError for Quartz {}
