//! ソース声に積むバッファと、その再生の範囲。

use sake_save::Save;
use crate::units::{Context, Frames, SampleData};
use super::*;

/// 鳴らす範囲と繰り返す範囲 (標本の番号)。[`Region::new`] が確かめる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = Region::ordered)]
pub struct Region {
    /// 鳴らす範囲。
    #[save(1)]
    pub(super) play: (u32, u32),
    /// 繰り返す範囲 (繰り返さなければ鳴らす範囲)。
    #[save(2)]
    pub(super) looped: (u32, u32),
    /// 繰り返す回数。
    #[save(3)]
    pub(super) loops: u8,
}

/// XAUDIO2_BUFFER の範囲の欄。確かめる前の、アプリの書いた語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// PlayBegin。
    pub begin: u32,
    /// PlayLength。
    pub length: u32,
    /// LoopBegin。
    pub loop_begin: u32,
    /// LoopLength。
    pub loop_length: u32,
    /// LoopCount。
    pub loops: u32,
}

impl Asked {
    /// 範囲の欄がどれも `grain` 標本の区切りの上にあるか (ADPCM のブロックの区切り)。
    #[must_use]
    pub fn on(self, grain: u32) -> bool {
        [self.begin, self.length, self.loop_begin, self.loop_length].into_iter().all(|frames| frames.checked_rem(grain) == Some(0))
    }
}

impl Region {
    /// `frames` 標本のバッファの、頼まれた範囲。
    ///
    /// # 契約
    /// - 拒む: 範囲がバッファの外、繰り返さないのに範囲を頼んだ、繰り返しの範囲が空・鳴らす範囲の終わりの外・鳴らし始めまでに終わる、255 を越える回数なら `None`
    /// - 後: 長さ 0 はそれぞれの終わりまで。鳴らす範囲も繰り返す範囲も空でなく、繰り返す範囲は鳴らし始めより後に終わる @kani(xaudio2_regions_are_ordered)
    #[must_use]
    pub fn new(Frames(frames): Frames, Asked { begin, length, loop_begin, loop_length, loops }: Asked) -> Option<Region> {
        let end = if length == 0 { frames } else { begin.checked_add(length)? };
        if begin >= end || end > frames {
            return None;
        }
        let loops = u8::try_from(loops).ok()?;
        if loops == 0 {
            return (loop_begin == 0 && loop_length == 0).then_some(Region { play: (begin, end), looped: (begin, end), loops });
        }
        let loop_end = if loop_length == 0 { end } else { loop_begin.checked_add(loop_length)? };
        (loop_begin < loop_end && loop_end <= end && loop_end > begin).then_some(Region { play: (begin, end), looped: (loop_begin, loop_end), loops })
    }

    /// 範囲の順が [`Region::new`] の答えの通りか。
    pub(super) const fn ordered(&self) -> bool {
        let ((begin, end), (first, turn)) = (self.play, self.looped);
        begin < end && first < turn && turn <= end && turn > begin
    }
}

/// 流れの中の、バッファの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// 後に続くバッファがある。
    #[save(1)]
    Middle,
    /// 流れの最後 (XAUDIO2_END_OF_STREAM)。
    #[save(2)]
    Last,
}

/// 待っているバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = Buffer::inside)]
pub struct Buffer {
    /// 標本の番地。
    #[save(1)]
    pub(super) data: SampleData,
    /// 知らせに渡す値。
    #[save(2)]
    pub(super) context: Context,
    /// 流れの中の位置。
    #[save(3)]
    pub(super) place: Place,
    /// 範囲。
    #[save(4)]
    pub(super) region: Region,
    /// 次に使う標本の番号。
    #[save(5)]
    pub(super) at: u32,
    /// 鳴らし始めたか。
    #[save(6)]
    pub(super) begun: bool,
}

impl Buffer {
    /// 鳴らす範囲の頭にいる、まだ鳴らし始めていないバッファ。
    #[must_use]
    pub const fn new(data: SampleData, context: Context, place: Place, region: Region) -> Buffer {
        Buffer { data, context, place, region, at: region.play.0, begun: false }
    }

    /// 次に使う標本が、鳴らす範囲か繰り返す範囲にあるか。
    pub(super) fn inside(&self) -> bool {
        self.at >= self.region.play.0.min(self.region.looped.0) && self.at <= self.turn()
    }

    /// 今の範囲の終わり (繰り返しが残っていれば繰り返す範囲の終わり)。
    pub(super) const fn turn(&self) -> u32 {
        if self.region.loops == 0 { self.region.play.1 } else { self.region.looped.1 }
    }

    /// 残る標本の数。
    ///
    /// # 契約
    /// - 後: 残りの繰り返しも合わせた数 (32 ビットの端で止まる)。終わりの無い繰り返しなら端 @kani(xaudio2_loops_add_up_to_the_rest)
    pub(super) fn rest(&self) -> u32 {
        let (first, end) = self.region.looped;
        match self.region.loops {
            0 => self.region.play.1.saturating_sub(self.at),
            ENDLESS => u32::MAX,
            loops => {
                let turns = end.saturating_sub(first).saturating_mul(u32::from(loops.saturating_sub(1)));
                end.saturating_sub(self.at).saturating_add(turns).saturating_add(self.region.play.1.saturating_sub(first))
            }
        }
    }
}
