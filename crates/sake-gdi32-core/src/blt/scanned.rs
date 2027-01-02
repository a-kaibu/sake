//! 転送元の画素を読む置き場。画面ごとの `StretchDIBits` が同じ大きさを確保し直さないように、次の呼び出しへ残す。

use sake_save::{Input, LoadError, Save, Writer};

/// [`super::MemoryDib::picture`] が使う置き場。中身は呼び出しの間だけ意味を持つので、保存には何も書かない。
#[derive(Debug, Default)]
pub struct Scanned {
    /// 読んだ走査線。
    pub(super) bytes: Vec<u8>,
    /// 一行の、変換する前の値。
    pub(super) raws: Vec<u32>,
    /// 転送先の形式にした画素 (上の行から)。
    pub pixels: Vec<u32>,
}

impl Save for Scanned {
    fn save(&self, _: &mut Writer) {}

    fn load(input: Input<'_>) -> Result<Scanned, LoadError> {
        <()>::load(input).map(|()| Scanned::default())
    }
}
