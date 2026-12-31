//! 駆動部へ渡す構造体のバイト。msacmdrv.h は 1 バイトに詰めて並べるので、番地の幅の欄があれば後ろの欄の場所は幅で決まる。

use sake_winapi::word::Word;

#[cfg(test)]
mod tests;

/// 幅 `width` のプログラムに渡す構造体。欄は詰めて足した順に並ぶ。
#[derive(Clone, Debug)]
pub struct Record {
    width: Word,
    bytes: Vec<u8>,
}

impl Record {
    /// 欄の無い構造体。
    #[must_use]
    pub const fn new(width: Word) -> Self {
        Self { width, bytes: Vec::new() }
    }

    /// 4 バイトの欄を足す。
    #[must_use]
    pub fn dword(mut self, value: u32) -> Self {
        self.bytes.extend(value.to_le_bytes());
        self
    }

    /// 番地の幅の欄 (ポインタと DWORD_PTR とハンドル) を足す。32 ビットは下の 32 ビット。
    ///
    /// # 契約
    /// - 後: 32 ビットは 4 バイト、x64 は 8 バイト @test(prop_the_fields_follow_in_order)
    #[must_use]
    pub fn long(mut self, value: u64) -> Self {
        let bytes = value.to_le_bytes();
        match self.width {
            Word::Narrow => self.bytes.extend(bytes.iter().take(4)),
            Word::Wide => self.bytes.extend(bytes),
        }
        self
    }

    /// 番地の幅の欄に、32 ビットの番地かハンドルを足す。
    #[must_use]
    pub fn pointer(self, value: u32) -> Self {
        self.long(u64::from(value))
    }

    /// 足した欄のバイト。
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        self.bytes
    }
}
