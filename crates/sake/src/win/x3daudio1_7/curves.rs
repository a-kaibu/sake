//! 距離の曲線: 音量・低音・減衰・残響の値。

use crate::win::ctx::DllState;
use crate::win::float::{ONE, Single};

use super::calculate::{LPF_DIRECT, LPF_REVERB, MATRIX, REDIRECT_TO_LFE, REVERB};
use super::layout::TURN;
use super::scene::{Emitter, Handle, Settings};
use super::work::{Step, Work};

/// 0.75。
const THREE_QUARTERS: u32 = 0x3F40_0000;

/// 曲線の番地が NULL のときの曲線。
#[derive(Clone, Copy, Debug)]
enum Standard {
    /// 距離 0 と 1 の値を結ぶ二点の曲線。
    Line(u32, u32),
    /// 1 より遠ければ距離の逆数、近ければ 1。
    Inverse,
}

/// 二点 `near` と `far` (距離と値) を結ぶ直線の、距離 `at` の値。
///
/// # 契約
/// - 後: 傾きに `near` からの距離を掛けて `near` の値を足した、演算ごとに丸めた値 @test(sake::guests x3dscene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn((Single, Single), (Single, Single), Single) -> Single)]
fn line(near: (Single, Single), far: (Single, Single), at: Single) -> Single {
    (far.1 - near.1) / (far.0 - near.0) * (at - near.0) + near.1
}

impl<D: DllState> Work<'_, '_, '_, D> {
    /// 番地 `curve` の曲線 (NULL なら `standard`) の、距離 `at` の値。
    ///
    /// # 契約
    /// - 拒む: 点を読めなければ access violation
    /// - 後: 距離を挟む二点を結ぶ直線の値。終わりの点より遠ければ終わりの値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32, Standard, Single) -> Step<Single>)]
    fn along(&mut self, curve: u32, standard: Standard, at: Single) -> Step<Single> {
        let (zero, one) = (self.floats.zero(), self.floats.one());
        if curve == 0 {
            return Ok(match standard {
                Standard::Line(near, far) if self.above(one, at) => line((zero, at.like(near)), (one, at.like(far)), at),
                Standard::Line(_, far) => at.like(far),
                Standard::Inverse if self.above(at, one) => one / at,
                Standard::Inverse => one,
            });
        }
        let [points, count]: [u32; 2] = self.read(curve)?;
        let point = |index: u32| points.wrapping_add(index.wrapping_mul(8));
        for index in 1..count {
            let far = self.value(point(index))?;
            if self.above(far, at) {
                let [near, near_value, _, far_value]: [u32; 4] = self.read(point(index.wrapping_sub(1)))?;
                return Ok(line((at.like(near), at.like(near_value)), (far, at.like(far_value)), at));
            }
        }
        self.value(point(count).wrapping_sub(4))
    }

    /// 減衰と残響の曲線の値を設定の欄へ、音量の曲線の値を行列へ書く。
    ///
    /// # 契約
    /// - 拒む: 曲線か方位を読めないか、答えを書けなければ access violation
    /// - 後: 頼まれた (`flags`) 欄と、頼まれていれば行列に、距離 `length` の曲線の値が在る。行列はチャンネルごとに一行目が音量で他は 0、低音のチャンネルは低音の行だけに低音の値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の欄を書いた後で止まる
    ///
    /// 篩型で絞らない: 旗と番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, &Handle, &Emitter, &Settings, u32, Single) -> Step<()>)]
    pub(super) fn curves(&mut self, handle: &Handle, emitter: &Emitter, settings: &Settings, flags: u32, length: Single) -> Step<()> {
        let at = length / emitter.scaler;
        let [volume, low, direct, reverb_direct, reverb] = emitter.curves;
        for (flag, curve, standard, field) in [
            (LPF_DIRECT, direct, Standard::Line(ONE, THREE_QUARTERS), 0x10),
            (LPF_REVERB, reverb_direct, Standard::Line(THREE_QUARTERS, THREE_QUARTERS), 0x14),
            (REVERB, reverb, Standard::Line(ONE, 0), 0x18),
        ] {
            if flags & flag != 0 {
                let value = self.along(curve, standard, at)?;
                self.write(settings.at.wrapping_add(field), value)?;
            }
        }
        if flags & MATRIX == 0 {
            return Ok(());
        }
        let volume = self.along(volume, Standard::Inverse, at)?;
        let redirect = flags & REDIRECT_TO_LFE != 0;
        if emitter.channels == 1 {
            self.write(settings.matrix, volume)?;
            for row in 1..settings.to {
                self.write(settings.cell(row, 0), self.floats.zero())?;
            }
            if redirect {
                let low = self.along(low, Standard::Inverse, at)?;
                self.write(settings.matrix.wrapping_add(handle.lfe.wrapping_mul(4)), low)?;
            }
            return Ok(());
        }
        let turn = self.floats.single(TURN);
        let mut routed = false;
        for channel in 0..emitter.channels {
            for row in 0..settings.to {
                self.write(settings.cell(row, channel), self.floats.zero())?;
            }
            let azimuth = self.value(emitter.azimuths.wrapping_add(channel.wrapping_mul(4)))?;
            if !self.equals(azimuth, turn) {
                self.write(settings.cell(0, channel), volume)?;
            } else if handle.lfe != u32::MAX {
                let low = self.along(low, Standard::Inverse, at)?;
                self.write(settings.cell(handle.lfe, channel), low)?;
                routed = true;
            }
        }
        if redirect && !routed {
            let low = self.along(low, Standard::Inverse, at)? / self.floats.count(settings.from);
            for channel in 0..settings.from {
                self.write(settings.cell(handle.lfe, channel), low)?;
            }
        }
        Ok(())
    }
}
