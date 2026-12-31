//! ゲストの quartz.dll (guest/crt/quartz.c) だけが呼ぶ口の DLL (guest/sakequartz.def)。状態は quartz のもの。

use super::view::{controls, movies};
use sake_quartz_core::making;
use sake_quartz_core::movie::{self, output};
use sake::win::api::{Api, api};

sake::win::leaf::leaf!(Sakequartz);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// 動画の復号と、音楽だけのフィルタグラフ。
pub static APIS: [Api; 14] = [
    api!(Sakequartz, "MusicGraph", narrow step(controls) making::MusicGraph),
    api!(Sakequartz, "MusicGraphOn", narrow step(controls) making::MusicGraphOn),
    api!(Sakequartz, "MpegOpen", narrow pure(movies) movie::open),
    api!(Sakequartz, "MpegClose", narrow pure(movies) movie::close),
    api!(Sakequartz, "MpegFeed", narrow pure(movies) movie::feed),
    api!(Sakequartz, "MpegEnd", narrow pure(movies) movie::end),
    api!(Sakequartz, "MpegTail", narrow pure(movies) movie::tail),
    api!(Sakequartz, "MpegRewind", narrow pure(movies) movie::rewind),
    api!(Sakequartz, "MpegFacts", narrow pure(movies) movie::facts),
    api!(Sakequartz, "MpegFull", narrow pure(movies) movie::full),
    api!(Sakequartz, "MpegDecode", narrow pure(movies) output::decode),
    api!(Sakequartz, "MpegBitRate", narrow pure(movies) output::bit_rate),
    api!(Sakequartz, "MpegDraw", narrow pure(movies) output::draw),
    api!(Sakequartz, "MpegSound", narrow pure(movies) output::sound),
];
