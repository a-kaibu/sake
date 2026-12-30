//! プロセスの音の大きさ。
//!
//! Windows は waveOutSetVolume・ミキサーの音量のコントロール・DirectSound の音を、プロセスの一つの音のセッションの大きさにする
//! (docs/measured/winmm.md)。sake は大きさを覚えて答え、鳴らす音へ掛けるのはホストに任せる ([`Louder`])。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::step::Ask;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 左右の音の大きさ (0 は無音、0xFFFF はそのままの大きさ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Volume {
    /// 左 (語の下の 16 ビット)。
    left: u16,
    /// 右 (語の上の 16 ビット)。
    right: u16,
}

impl Volume {
    /// waveOutSetVolume の語の大きさ。
    ///
    /// # 契約
    /// - 後: 下の 16 ビットが左、上の 16 ビットが右 @kani(wave_volume_words)
    #[must_use]
    pub const fn of(word: u32) -> Volume {
        let [left_low, left_high, right_low, right_high] = word.to_le_bytes();
        Volume { left: u16::from_le_bytes([left_low, left_high]), right: u16::from_le_bytes([right_low, right_high]) }
    }

    /// waveOutGetVolume の語。
    ///
    /// # 契約
    /// - 後: [`Volume::of`] で同じ大きさに戻る語 @kani(wave_volume_words)
    #[must_use]
    pub const fn word(self) -> u32 {
        let [left_low, left_high] = self.left.to_le_bytes();
        let [right_low, right_high] = self.right.to_le_bytes();
        u32::from_le_bytes([left_low, left_high, right_low, right_high])
    }

    /// 左右とも `level` の大きさ (ミキサーの音量のコントロールを変えたとき)。
    ///
    /// # 契約
    /// - 後: 左右とも `level` @kani(wave_volume_words)
    #[must_use]
    pub const fn even(level: u16) -> Volume {
        Volume { left: level, right: level }
    }

    /// 左の大きさ。
    #[must_use]
    pub const fn left(self) -> u16 {
        self.left
    }

    /// 右の大きさ。
    #[must_use]
    pub const fn right(self) -> u16 {
        self.right
    }

    /// 左右の大きい方 (ミキサーの音量のコントロールの値)。
    ///
    /// # 契約
    /// - 後: 左右のどちらかで、どちらよりも小さくない @kani(wave_volume_words)
    #[must_use]
    pub const fn loudest(self) -> u16 {
        if self.left > self.right { self.left } else { self.right }
    }
}

/// 変わった大きさをホストへ渡す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Louder(pub Volume);

impl Ask for Louder {
    type Reply = ();
}

/// プロセスの音のセッションの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Loudness {
    /// 今の大きさ。装置を閉じても残る。
    volume: Volume,
    /// 装置を開いている間に音量の関数が一度でも成功した (その間の二度目からの成功は最後のエラーを変えない)。
    reached: bool,
}

impl Default for Loudness {
    /// # 契約
    /// - 後: 左右ともそのままの大きさ @test(prop_the_volume_is_told_once_per_change)
    fn default() -> Loudness {
        Loudness { volume: Volume::even(u16::MAX), reached: false }
    }
}

impl Loudness {
    /// 今の大きさ。
    #[must_use]
    pub const fn volume(&self) -> Volume {
        self.volume
    }

    /// 開いている装置が無くなった。
    ///
    /// # 契約
    /// - 後: 次に装置を開いている間の初めての音量の関数が、また最後のエラーを 0 にする @test(prop_only_the_first_success_clears_the_error) @test(sake::guests waveinfo::the_default_host_matches_windows)
    pub const fn all_closed(&mut self) {
        self.reached = false;
    }

    /// 大きさを `volume` に変え、ホストへ渡すべきなら渡す大きさを答える。
    ///
    /// # 契約
    /// - 後: 大きさは `volume`。前と違えば `Some` @test(prop_the_volume_is_told_once_per_change) @test(the_volume_reaches_the_host_once_per_change)
    pub fn change(&mut self, volume: Volume) -> Option<Louder> {
        let changed = self.volume != volume;
        self.volume = volume;
        changed.then_some(Louder(volume))
    }

    /// 音量の関数の成功の後の最後のエラー。`open` は開いている装置があるか。
    ///
    /// # 契約
    /// - 後: 開いている装置が無いか、開いている間の初めての成功なら 0。他は変えない @test(prop_only_the_first_success_clears_the_error) @test(sake::guests waveinfo::the_default_host_matches_windows)
    pub const fn succeeded(&mut self, open: bool) -> Option<WinError> {
        if open && self.reached {
            return None;
        }
        self.reached = open;
        Some(WinError::SUCCESS)
    }
}
