//! DirectShow: MIDI の音楽 ([`music`]) を鳴らすフィルタグラフ ([`graph`]) と、動画の復号 ([`movie`])。
//!
//! ゲームの見るフィルタグラフは、ゲストの中で動く quartz.dll (guest/crt/quartz.c) が作り、音楽と復号だけをここへ頼む。quartz.dll が直に
//! 出す関数は sake のゲストに現れていない。返す値は Windows 実機の出力 (guest/comgraph.golden・graphmidi.golden) で確かめる。

pub mod cases;
pub mod graph;
pub(in crate::win) mod movie;
pub(in crate::win) mod music;
mod needs;
mod playback;
mod score;
mod stream;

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
    /// 開いた動画。
    movies: movie::Movies,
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
