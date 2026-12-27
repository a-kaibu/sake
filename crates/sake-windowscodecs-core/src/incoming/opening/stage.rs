//! デコーダーを作る途中の、直前の呼び出し。

use sake_save::Save;

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::incoming) enum Stage {
    /// 始まりの位置を聞いた。
    #[save(1)]
    Base,
    /// 名乗りを読んだ。
    #[save(2)]
    Sniff,
    /// 読み手を調べるために戻した。
    #[save(3)]
    Probe(#[save(1)] u32),
    /// 調べ終えて位置を聞いた。
    #[save(4)]
    Probed,
    /// 始まりへ戻した。
    #[save(5)]
    Rewound,
    /// もう一度位置を聞いた。
    #[save(6)]
    Placed,
    /// 大きさを聞いた。
    #[save(7)]
    Measured,
    /// シグネチャの位置へ移った。
    #[save(8)]
    AtSignature,
    /// シグネチャを読んだ。
    #[save(9)]
    Signature,
    /// 塊の見出しの位置へ移った。
    #[save(10)]
    AtHeader,
    /// 塊の見出しを読んだ。
    #[save(11)]
    Header,
    /// 塊の中身の位置へ移った。
    #[save(12)]
    AtData,
    /// 塊の中身を読んだ。
    #[save(13)]
    Data,
    /// PLTE の位置へ移った。
    #[save(14)]
    AtPalette {
        /// PLTE の塊の位置。
        #[save(1)]
        at: u64,
        /// 中身の長さ。
        #[save(2)]
        len: u32,
    },
    /// PLTE を読んだ。
    #[save(15)]
    Palette(#[save(1)] u64),
    /// 断る前に始まりへ戻した。
    #[save(16)]
    Leaving(#[save(1)] u32),
    /// シグネチャの位置へもう一度移った。
    #[save(17)]
    AtRecheck,
    /// シグネチャをもう一度読んだ。
    #[save(18)]
    Recheck,
    /// 一つ目のインターフェイスを尋ねた。
    #[save(19)]
    First,
    /// 参照を増やした。
    #[save(20)]
    Held,
    /// 二つ目のインターフェイスを尋ねた。
    #[save(21)]
    Second,
    /// 一つ目をもう一度尋ねた。
    #[save(22)]
    Again,
    /// 断る前に参照を返した。
    #[save(23)]
    Releasing(#[save(1)] u32),
    /// BMP の先頭へ移った。
    #[save(24)]
    AtBitmap,
    /// BMP のファイルの見出しを読んだ。
    #[save(25)]
    BitmapFile,
    /// BMP の見出しの長さを読んだ。
    #[save(26)]
    BitmapSize,
    /// BMP の見出しの残りを読んだ。
    #[save(27)]
    BitmapHeader,
    /// BMP の流れの大きさを聞いた。
    #[save(28)]
    BitmapMeasured,
    /// BMP のパレットかビットの欄を読んだ。
    #[save(29)]
    BitmapPalette(#[save(1)] u32),
    /// JPEG の流れの大きさを聞いた。
    #[save(30)]
    JpegMeasured,
    /// JPEG の流れの位置を聞いた。
    #[save(31)]
    JpegPlaced,
    /// JPEG の見出しを読み足した。
    #[save(32)]
    JpegHeader,
    /// GIF の塊をたどっている。
    #[save(33)]
    Gif,
}
