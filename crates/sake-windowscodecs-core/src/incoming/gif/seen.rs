//! OnDemand で通り過ぎた塊を覚える。中身は尋ねられるまで流れから読まないので、読む所だけを持つ。

use sake_save::Save;

use super::loading::{Extent, Listed, UNMEASURED_APPLICATION, extension};
use super::{APPLICATION, IMAGE, Inside};

#[cfg(test)]
mod tests;

/// 絵の記述子の中身の長さ (区切りを除く)。
const DESCRIPTOR_READ: u32 = 9;

/// 通り過ぎた塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Seen {
    /// 今の拡張の種類。
    label: u8,
    /// 今の応用の拡張が、まとめて読む中身を持つ名前。
    bulk: bool,
    /// 今の拡張の小塊の、塊の始まりからの位置と長さ。
    subs: Vec<Extent>,
    /// 前の絵より後の塊。
    blocks: Vec<Listed>,
}

impl Seen {
    /// まだ何も通り過ぎていない。
    ///
    /// # 契約
    /// - 後: 空 @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) const fn new() -> Self {
        Self { label: 0, bulk: false, subs: Vec::new(), blocks: Vec::new() }
    }

    /// 次の塊へ進んだ。
    ///
    /// # 契約
    /// - 後: 小塊は空 @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn enter(&mut self) {
        self.bulk = false;
        self.subs.clear();
    }

    /// 拡張の種類を見た。
    ///
    /// # 契約
    /// - 後: 覚える @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) const fn label(&mut self, label: u8) {
        self.label = label;
    }

    /// 応用の拡張の名前を読んだ。
    ///
    /// # 契約
    /// - 後: XMP の名前を覚える @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn named(&mut self, name: Option<&[u8]>) {
        self.bulk = name.is_none_or(|name| name.starts_with(UNMEASURED_APPLICATION));
    }

    /// 塊の始まりから `at` で小塊の長さ `len` を読んだ。
    ///
    /// # 契約
    /// - 後: 小塊を覚える @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn measured(&mut self, at: u64, len: u8) {
        self.subs.push(Extent { at, len: u32::from(len) });
    }

    /// 図形の制御を通り過ぎた。中身はたどりで読んでいる。
    ///
    /// # 契約
    /// - 後: 中身が読めていなければ `Unread` @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn control(&mut self, body: Option<[u8; 4]>) {
        self.blocks.push(match body {
            Some(body) => Listed::Control(body),
            None => Listed::Unread,
        });
    }

    /// 位置 `at` の、中身のある拡張を通り過ぎた。
    ///
    /// # 契約
    /// - 後: 注釈と 11 バイトの名前の応用は読むもの、文字の拡張とほかの応用は `Unread`、ほかの種類は並ばない @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn passed(&mut self, inside: Inside, at: u64) {
        let block = match (inside, self.label) {
            (Inside::Control | Inside::Image, _) => return,
            (Inside::Text { .. }, _) => Listed::Unread,
            // ほかの種類の拡張は、Windows の塊の並びに無い。
            (Inside::Skip { .. }, label) if label != 0xfe && label != 0xff => return,
            (Inside::Skip { .. }, label) => {
                // XMP の中身を尋ねたときの読み方は測っていないので、読まない塊にする。
                let named = label != 0xff || !self.bulk && self.subs.first().is_some_and(|first| first.len == u32::from(APPLICATION));
                // 応用の名前の小塊は、頭の読みに入る。
                let rest = match self.subs.split_first() {
                    Some((_, rest)) if label == 0xff => rest,
                    _ => &self.subs,
                };
                if named { Listed::Pending { label, at, parts: extension(label, rest) } } else { Listed::Unread }
            }
        };
        self.blocks.push(block);
    }

    /// 位置 `at` の絵に着いた。前の絵より後の塊と、この絵の記述子を渡す。
    ///
    /// # 契約
    /// - 後: 並びは空になる @test(sake_windowscodecs_core::incoming::gif::seen::tests::passed_blocks_are_remembered)
    pub(super) fn shot(&mut self, at: u64) -> Box<[Listed]> {
        self.blocks.push(Listed::Pending { label: IMAGE, at, parts: vec![Extent { at: 1, len: DESCRIPTOR_READ }] });
        core::mem::take(&mut self.blocks).into_boxed_slice()
    }
}
