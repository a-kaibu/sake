//! デコーダーを作る途中の、直前の呼び出し。

use sake_save::Save;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::incoming) enum Stage {
    /// 始まりの位置を聞いた。
    Base,
    /// 名乗りを読んだ。
    Sniff,
    /// 読み手を調べるために戻した。
    Probe(u32),
    /// 調べ終えて位置を聞いた。
    Probed,
    /// 始まりへ戻した。
    Rewound,
    /// もう一度位置を聞いた。
    Placed,
    /// 大きさを聞いた。
    Measured,
    /// シグネチャの位置へ移った。
    AtSignature,
    /// シグネチャを読んだ。
    Signature,
    /// 塊の見出しの位置へ移った。
    AtHeader,
    /// 塊の見出しを読んだ。
    Header,
    /// 塊の中身の位置へ移った。
    AtData,
    /// 塊の中身を読んだ。
    Data,
    /// PLTE の位置へ移った。
    AtPalette {
        /// PLTE の塊の位置。
        at: u64,
        /// 中身の長さ。
        len: u32,
    },
    /// PLTE を読んだ。
    Palette(u64),
    /// 断る前に始まりへ戻した。
    Leaving(u32),
    /// シグネチャの位置へもう一度移った。
    AtRecheck,
    /// シグネチャをもう一度読んだ。
    Recheck,
    /// 一つ目のインターフェイスを尋ねた。
    First,
    /// 参照を増やした。
    Held,
    /// 二つ目のインターフェイスを尋ねた。
    Second,
    /// 一つ目をもう一度尋ねた。
    Again,
    /// 断る前に参照を返した。
    Releasing(u32),
    /// BMP の先頭へ移った。
    AtBitmap,
    /// BMP のファイルの見出しを読んだ。
    BitmapFile,
    /// BMP の見出しの長さを読んだ。
    BitmapSize,
    /// BMP の見出しの残りを読んだ。
    BitmapHeader,
    /// BMP の流れの大きさを聞いた。
    BitmapMeasured,
    /// BMP のパレットかビットの欄を読んだ。
    BitmapPalette(u32),
    /// JPEG の流れの大きさを聞いた。
    JpegMeasured,
    /// JPEG の流れの位置を聞いた。
    JpegPlaced,
    /// JPEG の見出しを読み足した。
    JpegHeader,
    /// GIF の塊をたどっている。
    Gif,
}
