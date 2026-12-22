//! プロセスの音の大きさ。
//!
//! Windows は waveOutSetVolume・ミキサーの音量のコントロール・DirectSound の音を、プロセスの一つの音のセッションの大きさにする
//! (docs/measured/winmm.md)。sake は大きさを覚えて答え、鳴らす音へ掛けるのはホスト ([`Sound::Volume`]) に任せる。

use crate::end::End;
use crate::host::{Output, Sound};
use crate::win::api::unsupported;
use crate::win::cases::WinmmCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Winmm;

/// 左右の音の大きさ (0 は無音、0xFFFF はそのままの大きさ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Volume {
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
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32) -> Volume)]
    pub(super) const fn of(word: u32) -> Volume {
        let [left_low, left_high, right_low, right_high] = word.to_le_bytes();
        Volume { left: u16::from_le_bytes([left_low, left_high]), right: u16::from_le_bytes([right_low, right_high]) }
    }

    /// waveOutGetVolume の語。
    ///
    /// # 契約
    /// - 後: [`Volume::of`] で同じ大きさに戻る語 @kani(wave_volume_words)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Volume) -> u32)]
    pub(super) const fn word(self) -> u32 {
        let [left_low, left_high] = self.left.to_le_bytes();
        let [right_low, right_high] = self.right.to_le_bytes();
        u32::from_le_bytes([left_low, left_high, right_low, right_high])
    }

    /// 左右とも `level` の大きさ (ミキサーの音量のコントロールを変えたとき)。
    ///
    /// # 契約
    /// - 後: 左右とも `level` @kani(wave_volume_words)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn(u16) -> Volume)]
    pub(super) const fn even(level: u16) -> Volume {
        Volume { left: level, right: level }
    }

    /// 左右の大きい方 (ミキサーの音量のコントロールの値)。
    ///
    /// # 契約
    /// - 後: 左右のどちらかで、どちらよりも小さくない @kani(wave_volume_words)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Volume) -> u16)]
    pub(super) const fn loudest(self) -> u16 {
        if self.left > self.right { self.left } else { self.right }
    }
}

/// プロセスの音のセッションの状態。
#[derive(Debug)]
pub struct Loudness {
    /// 今の大きさ。装置を閉じても残る。
    volume: Volume,
    /// 装置を開いている間に音量の関数が一度でも成功した (その間の二度目からの成功は最後のエラーを変えない)。
    reached: bool,
}

impl Default for Loudness {
    /// # 契約
    /// - 後: 左右ともそのままの大きさ @test(sake::guests waveinfo::the_default_host_matches_windows)
    fn default() -> Loudness {
        Loudness { volume: Volume::even(u16::MAX), reached: false }
    }
}

impl Loudness {
    /// 今の大きさ。
    ///
    /// # 契約
    /// - 後: 最後に決めた大きさ @test(sake::guests waveinfo::the_default_host_matches_windows)
    pub(super) const fn volume(&self) -> Volume {
        self.volume
    }

    /// 開いている装置が無くなった。
    ///
    /// # 契約
    /// - 後: 次に装置を開いている間の初めての音量の関数が、また最後のエラーを 0 にする @test(sake::guests waveinfo::the_default_host_matches_windows)
    /// - 変える: self.reached
    pub(super) const fn all_closed(&mut self) {
        self.reached = false;
    }
}

/// 大きさを `volume` に変え、変わればホストへ渡す。
///
/// # 契約
/// - 拒む: 値の変わったことをウィンドウへ知らせるミキサーが開いていれば `Unsupported`
/// - 後: 大きさは `volume`。前と違えば [`Sound::Volume`] をホストへ渡す @test(the_volume_reaches_the_host_once_per_change)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(sake::guests waveinfo::the_default_host_matches_windows)
pub(super) fn change(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, volume: Volume) -> Result<(), End> {
    let (winmm, _, env) = ctx.parts();
    if winmm.mixers.notifies() {
        return Err(unsupported(api, WinmmCase::MixerNotice));
    }
    if winmm.loudness.volume != volume {
        winmm.loudness.volume = volume;
        env.outputs.push(Output::Sound(Sound::Volume { left: volume.left, right: volume.right }));
    }
    Ok(())
}

/// 音量の関数の成功の後の最後のエラー。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 開いている装置が無いか、開いている間の初めての成功なら 0。他は変えない @test(sake::guests waveinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn succeeded(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let winmm = ctx.dll_mut();
    let open = winmm.any_open();
    if open && winmm.loudness.reached {
        return Ok(());
    }
    winmm.loudness.reached = open;
    ctx.set_last_error(WinError::SUCCESS)
}
