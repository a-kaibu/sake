//! MIXERLINEA・MIXERLINECONTROLSA・MIXERCONTROLDETAILS の大きさと欄。mmsystem の構造体は 1 バイト詰めで、
//! dwUser・pamxctrl・hwndOwner・paDetails が番地の幅なので、x64 では大きさと後ろの欄の位置が変わる。

use sake_winapi::portable::{MixerControlsAt, MixerDetailsAt};
use sake_winapi::step::Halt;
use sake_winapi::encoding::Encoding;
use sake_winapi::word::Word;

use super::{MixerCase, Mixing};

/// 三つの構造体の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sizes {
    /// MIXERLINEA。
    pub(super) line: u32,
    /// MIXERLINECONTROLSA。
    pub(super) controls: u32,
    /// MIXERCONTROLDETAILS。
    pub(super) details: u32,
}

impl Sizes {
    /// 文字の形の MIXERLINE の大きさ。
    ///
    /// # 契約
    /// - 後: W 版は名前の欄が 2 倍で、112 バイト大きい @test(prop_a_wide_line_shifts_past_the_user_value)
    pub(super) const fn line_of(self, chars: Encoding) -> u32 {
        match chars {
            Encoding::Ansi => self.line,
            Encoding::Wide => self.line.saturating_add(112),
        }
    }
}

/// 幅 `word` の大きさ。
///
/// # 契約
/// - 後: 番地の欄が一つ増えるごとに 4 バイト大きい @test(prop_a_wide_line_shifts_past_the_user_value)
pub(super) const fn sizes(word: Word) -> Sizes {
    match word {
        Word::Narrow => Sizes { line: 168, controls: 24, details: 24 },
        Word::Wide => Sizes { line: 172, controls: 28, details: 32 },
    }
}

/// MIXERLINECONTROLSA の欄。
pub(super) struct Listing {
    pub(super) size: u32,
    pub(super) id: u32,
    pub(super) wanted: u32,
    pub(super) count: u32,
    pub(super) control_size: u32,
    /// pamxctrl。4 GiB を超える番地は、書けない番地 (すべて 1) にする。
    pub(super) array: u32,
}

/// MIXERCONTROLDETAILS の欄。
pub(super) struct Details {
    pub(super) size: u32,
    pub(super) id: u32,
    pub(super) channels: u32,
    /// cMultipleItems (hwndOwner と重なる下の 4 バイト)。
    pub(super) multiple: u32,
    pub(super) value_size: u32,
    /// paDetails。4 GiB を超える番地は、読み書きできない番地 (すべて 1) にする。
    pub(super) values: u32,
}

/// 二語の番地を 32 ビットの番地にする。
const fn address(low: u32, high: u32) -> u32 {
    if high == 0 { low } else { u32::MAX }
}

impl Mixing<'_> {
    /// 幅の形の MIXERLINECONTROLSA を読む。
    pub(super) fn listing(&mut self, addr: MixerControlsAt) -> Result<Listing, Halt> {
        let at = addr.at().get();
        let [size, id, wanted, count, control_size, array] = self.words::<6>(at, MixerCase::UnreadableLineControls)?;
        let high = match addr.width() {
            Word::Narrow => 0,
            Word::Wide => self.words::<7>(at, MixerCase::UnreadableLineControls)?[6],
        };
        Ok(Listing { size, id, wanted, count, control_size, array: address(array, high) })
    }

    /// 幅の形の MIXERCONTROLDETAILS を読む。
    pub(super) fn details(&mut self, addr: MixerDetailsAt) -> Result<Details, Halt> {
        let at = addr.at().get();
        let case = MixerCase::UnreadableControlDetails;
        match addr.width() {
            Word::Narrow => {
                let [size, id, channels, multiple, value_size, values] = self.words::<6>(at, case)?;
                Ok(Details { size, id, channels, multiple, value_size, values })
            }
            Word::Wide => {
                let [size, id, channels, multiple, _, value_size, low, high] = self.words::<8>(at, case)?;
                Ok(Details { size, id, channels, multiple, value_size, values: address(low, high) })
            }
        }
    }
}
