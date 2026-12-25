//! 音源と聴き手の円錐: 向きから外れた音を弱める。

use sake::win::ctx::DllState;
use sake_float::Single;

use sake_media_core::x3daudio::build::Opening;
use super::calculate::{LPF_DIRECT, LPF_REVERB, MATRIX, REVERB};
use sake_media_core::x3daudio::layout::{EPSILON, TURN};
use sake_media_core::x3daudio::scene::{Emitter, Handle, Listener, Settings, Vector, minus};
use super::work::{Step, Work};

/// 円錐の、音量・減衰・残響の係数。
#[derive(Clone, Copy, Debug)]
struct Factors {
    /// 音量。
    volume: Single,
    /// 二つの減衰。
    muffle: Single,
    /// 残響。
    reverb: Single,
}

impl<D: DllState> Work<'_, '_, '_, D> {
    /// 番地 `cone` の円錐の、向き `axis` から見た方向 `toward` (長さ `length`) の係数。
    ///
    /// # 契約
    /// - 拒む: 円錐を読めなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 外側の角が 0 なら外側の値、内側の角が一回りか長さが 0 なら内側の値、他は余弦で補った値 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, u32, (Vector, Single), Vector) -> Step<Factors>)]
    fn factors(&mut self, cone: u32, (toward, length): (Vector, Single), axis: Vector) -> Step<Factors> {
        let words: [u32; 8] = self.read(cone)?;
        let [inner, outer, near_volume, far_volume, near_muffle, far_muffle, near_reverb, far_reverb] = self.floats.singles(words);
        let (zero, turn, least) = (self.floats.zero(), self.floats.single(TURN), self.floats.single(EPSILON));
        let opening = if self.equals(outer, zero) {
            Opening::Outer
        } else if self.equals(inner, turn) || self.reaches(least, length) {
            Opening::Inner
        } else {
            let (opening, seen) = self.build.opening((toward, length), axis, (inner, outer))?;
            self.note(seen);
            opening
        };
        let pick = |near: Single, far: Single| match opening {
            Opening::Inner => near,
            Opening::Outer => far,
            Opening::Between(rate) => (far - near) * rate + near,
        };
        Ok(Factors { volume: pick(near_volume, far_volume), muffle: pick(near_muffle, far_muffle), reverb: pick(near_reverb, far_reverb) })
    }

    /// 一つのチャンネルの音源の円錐の係数を、曲線の値に掛ける。
    ///
    /// # 契約
    /// - 拒む: 円錐か答えに触れられなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 頼まれた (`flags`) 欄に係数を掛けた。音量は行列の一つ目と低音の欄に掛ける @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の欄を書いた後で止まる
    ///
    /// 篩型で絞らない: 旗と番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, &Handle, &Listener, &Emitter, &Settings, u32, Single) -> Step<()>)]
    pub(super) fn emitter_cone(&mut self, handle: &Handle, listener: &Listener, emitter: &Emitter, settings: &Settings, flags: u32, length: Single) -> Step<()> {
        let factors = self.factors(emitter.cone, (minus(listener.position, emitter.position), length), emitter.front)?;
        if flags & MATRIX != 0 {
            self.scale(settings.matrix, factors.volume)?;
            if handle.lfe != u32::MAX {
                self.scale(settings.matrix.wrapping_add(handle.lfe.wrapping_mul(4)), factors.volume)?;
            }
        }
        for (flag, field, factor) in [(LPF_DIRECT, 0x10, factors.muffle), (LPF_REVERB, 0x14, factors.muffle), (REVERB, 0x18, factors.reverb)] {
            if flags & flag != 0 {
                self.scale(settings.at.wrapping_add(field), factor)?;
            }
        }
        Ok(())
    }

    /// 聴き手の円錐の係数を、曲線の値に効かせる。減衰は掛けずに引く。
    ///
    /// # 契約
    /// - 拒む: 円錐・方位・答えに触れられなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 音量は行列の一行目の全てのチャンネルと低音の欄に掛け、減衰は引いて負なら 0、残響は掛けた @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の欄を書いた後で止まる
    ///
    /// 篩型で絞らない: 旗と番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, &Handle, &Listener, &Emitter, &Settings, u32, Single) -> Step<()>)]
    pub(super) fn listener_cone(&mut self, handle: &Handle, listener: &Listener, emitter: &Emitter, settings: &Settings, flags: u32, length: Single) -> Step<()> {
        let factors = self.factors(listener.cone, (minus(emitter.position, listener.position), length), listener.front)?;
        if flags & MATRIX != 0 {
            for channel in 0..emitter.channels {
                self.scale(settings.cell(0, channel), factors.volume)?;
            }
            if handle.lfe != u32::MAX && emitter.channels == 1 {
                self.scale(settings.matrix.wrapping_add(handle.lfe.wrapping_mul(4)), factors.volume)?;
            } else if handle.lfe != u32::MAX {
                let turn = self.floats.single(TURN);
                for channel in 0..emitter.channels {
                    let azimuth = self.value(emitter.azimuths.wrapping_add(channel.wrapping_mul(4)))?;
                    if self.equals(azimuth, turn) {
                        self.scale(settings.cell(handle.lfe, channel), factors.volume)?;
                    }
                }
            }
        }
        let zero = self.floats.zero();
        for (flag, field) in [(LPF_DIRECT, 0x10), (LPF_REVERB, 0x14)] {
            if flags & flag != 0 {
                let at = settings.at.wrapping_add(field);
                let left = self.value(at)? - factors.muffle;
                let left = if self.above(zero, left) { zero.after(sake_float::Raised::of(&[left])) } else { left };
                self.write(at, left)?;
            }
        }
        if flags & REVERB != 0 {
            self.scale(settings.at.wrapping_add(0x18), factors.reverb)?;
        }
        Ok(())
    }
}
