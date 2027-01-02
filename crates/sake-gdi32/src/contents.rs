//! ハンドルの指すオブジェクト。

use sake_save::Save;

use crate::*;

/// GDI のオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// メモリ DC。
    Dc(Box<Dc>),
    /// ビットマップ。選ばれている DC があればその DC。
    Bitmap(Bitmap, Option<Hgdi>),
    /// ブラシ。
    Brush(Brush),
    /// 論理パレットの項目 (PALETTEENTRY の 4 バイトをそのまま。peFlags も変えない)。
    Palette(Vec<u32>, PaletteOrigin),
    /// ペン。
    Pen(Pen),
    /// 論理フォント。消したフォントも GetObjectType は OBJ_FONT のまま残る (guest/fontselect.golden)。
    Font(Box<Font>, Life),
    /// 論理的な色空間 (標準のオブジェクトの番号 20 と CreateColorSpaceA・CreateColorSpaceW)。
    ColorSpace(colorspace::ColorSpace, Life),
    /// 領域。常に正規の形 (走査線の分解) で持つ。
    Region(Held),
    /// 開いているメタファイルの DC。
    MetaDc(Box<metafile::Recording>),
    /// 閉じたメタファイル。
    Metafile(metafile::Metafile),
}
