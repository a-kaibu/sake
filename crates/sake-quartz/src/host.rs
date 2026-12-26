//! ゲストの quartz.dll (guest/crt/quartz.c) だけが呼ぶ口の DLL (guest/sakequartz.def)。状態は quartz のもの。

use super::movie::{mpeg_bit_rate, mpeg_close, mpeg_decode, mpeg_draw, mpeg_end, mpeg_facts, mpeg_feed, mpeg_full, mpeg_open, mpeg_rewind, mpeg_sound, mpeg_tail, music_graph, music_graph_on};
use sake::win::api::{Api, api};

sake::win::leaf::leaf!(Sakequartz);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 動画の復号と、音楽だけのフィルタグラフ。
pub static APIS: [Api; 14] = [
    api!(Sakequartz, "MusicGraph", music_graph),
    api!(Sakequartz, "MusicGraphOn", music_graph_on),
    api!(Sakequartz, "MpegOpen", mpeg_open),
    api!(Sakequartz, "MpegClose", mpeg_close),
    api!(Sakequartz, "MpegFeed", mpeg_feed),
    api!(Sakequartz, "MpegEnd", mpeg_end),
    api!(Sakequartz, "MpegTail", mpeg_tail),
    api!(Sakequartz, "MpegRewind", mpeg_rewind),
    api!(Sakequartz, "MpegFacts", mpeg_facts),
    api!(Sakequartz, "MpegFull", mpeg_full),
    api!(Sakequartz, "MpegDecode", mpeg_decode),
    api!(Sakequartz, "MpegBitRate", mpeg_bit_rate),
    api!(Sakequartz, "MpegDraw", mpeg_draw),
    api!(Sakequartz, "MpegSound", mpeg_sound),
];
