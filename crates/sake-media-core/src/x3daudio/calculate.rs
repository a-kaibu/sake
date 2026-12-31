//! X3DAudioCalculate の手順。

use sake_cpu::f80::Function;

use sake_float::{Raised, Single};

use super::build::{Build, dot};
use super::layout::{EPSILON, low_channel};
use super::scene::{Emitter, Handle, Listener, Settings, Vector, cross, minus};
use super::shape::{Shape, shape};
use sake_winapi::word::Word;
use super::work::{Memory, Step, Work};

/// X3DAUDIO_CALCULATE_MATRIX: 行列。
pub(super) const MATRIX: u32 = 0x1;
/// X3DAUDIO_CALCULATE_DELAY: 左右の耳の遅れ。
const DELAY: u32 = 0x2;
/// X3DAUDIO_CALCULATE_LPF_DIRECT: 直接音の減衰。
pub(super) const LPF_DIRECT: u32 = 0x4;
/// X3DAUDIO_CALCULATE_LPF_REVERB: 残響へ送る音の減衰。
pub(super) const LPF_REVERB: u32 = 0x8;
/// X3DAUDIO_CALCULATE_REVERB: 残響の量。
pub(super) const REVERB: u32 = 0x10;
/// X3DAUDIO_CALCULATE_DOPPLER: ドップラーの比。
const DOPPLER: u32 = 0x20;
/// X3DAUDIO_CALCULATE_EMITTER_ANGLE: 音源の向きと聴き手の方向の角。
const EMITTER_ANGLE: u32 = 0x40;
/// X3DAUDIO_CALCULATE_ZEROCENTER: 正面の中央の話者を使わない。
pub(super) const ZERO_CENTER: u32 = 0x1_0000;
/// X3DAUDIO_CALCULATE_REDIRECT_TO_LFE: 低音の話者へも送る。
pub(super) const REDIRECT_TO_LFE: u32 = 0x2_0000;
/// 曲線か円錐を使う答え。
const CURVED: u32 = MATRIX | LPF_DIRECT | LPF_REVERB | REVERB;
/// X3DAudioInitialize に渡す、話者の配置と音の速さ (単精度のビット)。
#[derive(Clone, Copy, Debug)]
pub struct Setup {
    /// 話者の配置のビット。
    pub mask: u32,
    /// 音の速さのビット。
    pub speed: u32,
}

impl Setup {
    /// ハンドルに書く五つの語: 配置・話者の数・低音の欄・速さ・速さのビットから 1 を引いた値。
    ///
    /// # 契約
    /// - 後: 配置 0 の話者の数は 1 (実機は消せるビットが無くなるまでに一度数える) @test(a_handle_keeps_the_mask_and_counts_its_speakers)
    #[must_use]
    pub fn handle(self) -> [u32; 5] {
        let Setup { mask, speed } = self;
        [mask, mask.count_ones().max(1), low_channel(mask), speed, speed.wrapping_sub(1)]
    }
}

/// X3DAudioCalculate の引数。
#[derive(Clone, Copy, Debug)]
pub struct Arguments {
    /// ハンドルの番地。
    pub handle: u32,
    /// 聴き手の番地。
    pub listener: u32,
    /// 音源の番地。
    pub emitter: u32,
    /// 頼む欄の旗。
    pub flags: u32,
    /// 設定の構造体の番地。
    pub settings: u32,
    /// プログラムの番地の幅。
    pub width: Word,
}

impl<M: Memory> Work<'_, M> {
    /// ハンドル・聴き手・音源・旗・設定の番地 `args` の計算。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 頼まれた欄を書いた @test(sake::guests x3dplace::the_default_host_matches_windows) @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 前の欄を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, Arguments) -> Step<M, ()>)]
    pub(super) fn calculate(&mut self, asked: Arguments) -> Step<M, ()> {
        let Arguments { handle, listener, emitter, flags, settings: at, width } = asked;
        let shape = shape(width);
        let handle = self.handle(handle)?;
        let listener = self.listener(listener)?;
        let emitter = self.emitter(emitter)?;
        let [matrix, delays] = [self.pointer(at)?, self.pointer(at.wrapping_add(shape.pointer))?];
        let [from, to]: [u32; 2] = self.read(at.wrapping_add(shape.settings_counts()))?;
        // 答えの欄は二つの番地の欄の後ろに並ぶので、広がった分だけ後ろにある。
        let at = at.wrapping_add(shape.answers_shift());
        let settings = Settings { answers: at, matrix, from, to };
        let toward = minus(listener.position, emitter.position);
        let length = self.build.length(toward);
        self.write(at.wrapping_add(0x24), length)?;
        let least = self.floats.single(EPSILON);
        let apart = self.above(length, least);
        if flags & EMITTER_ANGLE != 0 {
            let cosine = if apart { self.build.share(toward, emitter.front, length) } else { self.floats.zero() };
            let angle = match self.build {
                Build::X87 => cosine.wide().arc_cosine().single(),
                Build::Sse2 => cosine.double().arc_cosine().single(),
            };
            self.write(at.wrapping_add(0x20), angle)?;
        }
        if flags & CURVED != 0 {
            self.curves(&handle, &emitter, &settings, flags, length)?;
            if emitter.channels == 1 && emitter.cone != 0 {
                self.emitter_cone(&handle, &listener, &emitter, &settings, flags, length)?;
            }
            if listener.cone != 0 {
                self.listener_cone(&handle, &listener, &emitter, &settings, flags, length)?;
            }
            if flags & MATRIX != 0 {
                self.matrix(&handle, &listener, &emitter, &settings, flags)?;
            }
        }
        if flags & DELAY != 0 {
            self.delays(&listener, &emitter, delays)?;
        }
        if flags & DOPPLER == 0 {
            return Ok(());
        }
        let (zero, one) = (self.floats.zero(), self.floats.one());
        let [factor, heard, sounded] = if apart {
            let [heard, sounded] = [listener.velocity, emitter.velocity].map(|velocity| self.build.share(toward, velocity, length));
            let [hearing, sounding] = [heard, sounded].map(|speed| self.limited(emitter.doppler * speed, handle.limit));
            [(handle.speed - hearing) / (handle.speed - sounding), heard, sounded]
        } else {
            [one, zero, zero]
        };
        self.write(at.wrapping_add(0x1C), factor)?;
        self.write(at.wrapping_add(0x2C), heard)?;
        self.write(at.wrapping_add(0x28), sounded)
    }

    /// 速さ `speed` を、`limit` と -`limit` の間に収めた値。
    ///
    /// # 契約
    /// - 後: 上限より大きければ上限、他は -上限との大きい方。NaN はそのまま @test(sake::guests x3dscene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Single, Single) -> Single)]
    fn limited(&mut self, speed: Single, limit: Single) -> Single {
        if self.above(speed, limit) { limit.after(Raised::of(&[speed])) } else { (-limit).max(speed) }
    }

    /// 左右の耳の遅れを番地 `out` の二つの欄に書く。
    ///
    /// # 契約
    /// - 拒む: 書けなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 音が右にあれば一つ目、他は二つ目の欄が方位の正弦で、もう片方は 0。真上と真下は両方 0 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 一つ目の欄を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, &Listener, &Emitter, u32) -> Step<M, ()>)]
    fn delays(&mut self, listener: &Listener, emitter: &Emitter, out: u32) -> Step<M, ()> {
        let v = minus(emitter.position, listener.position);
        let right = cross(listener.top, listener.front);
        let [beside, ahead] = [right, listener.front].map(|axis| match self.build {
            Build::X87 => {
                let ([vx, vy, vz], [ax, ay, az]) = (v, axis);
                vz * az + vy * ay + vx * ax
            }
            Build::Sse2 => dot(v, axis),
        });
        let (zero, least) = (self.floats.zero(), self.floats.single(EPSILON));
        let second = out.wrapping_add(4);
        let mut flat = true;
        for (one, other) in [(least, beside), (least, ahead), (beside, -least), (ahead, -least)] {
            flat = flat && self.reaches(one, other);
        }
        if flat {
            self.write(out, zero)?;
            return self.write(second, zero);
        }
        let righted = self.above(beside, zero);
        let sine = match self.build {
            Build::X87 => {
                let angle = beside.wide().angle_from(ahead.wide());
                (if righted { angle } else { -angle }).trig(Function::Sin)?.single()
            }
            Build::Sse2 => {
                let angle = beside.double().angle_from(ahead.double());
                (if righted { angle } else { angle.flipped() }).trig(Function::Sin)?.single()
            }
        };
        let (first, other) = if righted { (sine, zero) } else { (zero, sine) };
        self.write(out, first)?;
        self.write(second, other)
    }

    /// 番地 `at` のハンドル。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation
    /// - 後: X3DAudioInitialize が書いた欄 @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<M, Handle>)]
    fn handle(&mut self, at: u32) -> Step<M, Handle> {
        let [mask, _, lfe, speed, limit]: [u32; 5] = self.read(at)?;
        Ok(Handle { mask, lfe, speed: self.floats.single(speed), limit: self.floats.single(limit) })
    }

    /// 番地 `at` から並ぶ、向き・上の向き・位置・速度。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation
    /// - 後: 続いた四つのベクトル @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<M, [Vector; 4]>)]
    fn vectors(&mut self, at: u32) -> Step<M, [Vector; 4]> {
        let [fx, fy, fz, tx, ty, tz, px, py, pz, vx, vy, vz]: [u32; 12] = self.read(at)?;
        Ok([[fx, fy, fz], [tx, ty, tz], [px, py, pz], [vx, vy, vz]].map(|words| self.floats.singles(words)))
    }

    /// 番地 `at` の X3DAUDIO_LISTENER。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation
    /// - 後: 構造体の欄 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<M, Listener>)]
    fn listener(&mut self, at: u32) -> Step<M, Listener> {
        let [front, top, position, velocity] = self.vectors(at)?;
        let cone = self.pointer(at.wrapping_add(Shape::listener_cone()))?;
        Ok(Listener { front, top, position, velocity, cone })
    }

    /// 番地 `at` の X3DAUDIO_EMITTER。
    ///
    /// # 契約
    /// - 拒む: 読めなければ access violation
    /// - 後: 構造体の欄 @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Self, u32) -> Step<M, Emitter>)]
    fn emitter(&mut self, at: u32) -> Step<M, Emitter> {
        let shape = shape(self.width);
        let cone = self.pointer(at)?;
        let [front, top, position, velocity] = self.vectors(at.wrapping_add(shape.emitter_vectors()))?;
        let [reach, angle, channels, radius]: [u32; 4] = self.read(at.wrapping_add(shape.emitter_values()))?;
        let mut pointers = [0; 6];
        for (index, pointer) in (0..).zip(&mut pointers) {
            *pointer = self.pointer(at.wrapping_add(shape.emitter_pointer(index)))?;
        }
        let [azimuths, volume, low, direct, reverb_direct, reverb] = pointers;
        let [scaler, doppler]: [u32; 2] = self.read(at.wrapping_add(shape.emitter_scalers()))?;
        let single = |bits: u32| self.floats.single(bits);
        Ok(Emitter {
            cone,
            front,
            top,
            position,
            velocity,
            inner: (single(reach), single(angle)),
            channels,
            radius: single(radius),
            azimuths,
            curves: [volume, low, direct, reverb_direct, reverb],
            scaler: single(scaler),
            doppler: single(doppler),
        })
    }
}
