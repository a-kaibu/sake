//! Microsoft ADPCM の形式の欄とブロックの復号。xaudio2_9.dll の出力とビット単位で同じ (guest/xaudioadpcm.golden と
//! guest/xaudioadpcmt.golden)。msacm32 の復号とは、予測を 256 で割る丸め方と、表の外の係数の番号の扱いが違う。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_save::Save;

use crate::units::Channels;

/// 作る時に求められる、7 つの係数の組 (mmreg.h の表)。
const STANDARD: [[i16; 2]; 7] = [[256, 0], [512, -256], [0, 0], [192, 64], [240, 0], [460, -208], [392, -232]];
/// ブロックの頭の番号ごとの復号の係数。7 より後の番号も xaudio2_9.dll は読む (表の後ろに並ぶ値を係数にする。guest/xaudioadpcmt.golden で
/// 測った 0 から 22)。23 から後は、DLL の版が表の後ろに置くものしだいになる。
const COEFFICIENTS: [(i32, i32); 23] = [(256, 0), (512, -256), (0, 0), (192, 64), (240, 0), (460, -208), (392, -232), (230, 256), (230, 512), (230, 0), (230, 192), (307, 240), (409, 460), (512, 392), (614, 230), (768, 230), (614, 230), (512, 230), (409, 307), (307, 409), (230, 512), (230, 614), (230, 768)];
/// ニブルごとの、次の刻み幅の倍率 (256 分の 1)。
const ADAPT: [i32; 16] = [230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230];
/// 刻み幅の下限。
const LEAST_STEP: i32 = 16;

/// ADPCMWAVEFORMAT の、WAVEFORMATEX の後ろの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adpcm {
    /// wSamplesPerBlock。
    pub frames: u16,
    /// wNumCoef。
    pub count: u16,
    /// aCoef。
    pub pairs: [[i16; 2]; 7],
}

impl Adpcm {
    /// nBlockAlign が `align` の `channels` チャンネルの形式として受けるなら、そのブロック。
    ///
    /// # 契約
    /// - 拒む: 1・2 チャンネルでない、ブロックの標本の数が 32・64・128・256・512 でない・nBlockAlign と合わない、係数が標準の 7 組でないなら `None`
    #[must_use]
    pub fn block(self, channels: Channels, align: u16) -> Option<Block> {
        let block = Block::new(u32::from(self.frames))?;
        (channels.count() <= 2 && self.count == 7 && self.pairs == STANDARD && block.bytes(channels) == u32::from(align)).then_some(block)
    }
}

/// ADPCM のブロック一つの標本の数 (32・64・128・256・512)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |block: &Block| Block::new(block.0).is_some())]
pub struct Block(u32);

impl Block {
    /// 一番大きいブロックの標本の数。
    pub const MOST: u32 = 512;

    /// `frames` 標本のブロック。
    ///
    /// # 契約
    /// - 拒む: 32 から 512 の 2 の冪でなければ `None`
    #[must_use]
    pub const fn new(frames: u32) -> Option<Block> {
        if frames >= 32 && frames <= Block::MOST && frames.is_power_of_two() { Some(Block(frames)) } else { None }
    }

    /// ブロックの標本の数。
    #[must_use]
    pub const fn frames(self) -> u32 {
        self.0
    }

    /// `channels` チャンネルのブロックのバイト数 (チャンネルごとに頭の 7 バイトと、頭の 2 標本の後の 4 ビットの標本)。
    #[must_use]
    pub fn bytes(self, channels: Channels) -> u32 {
        (self.0.saturating_sub(2) / 2).saturating_add(7).saturating_mul(u32::from(channels.count()))
    }
}

/// 係数の分からない番号のブロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured(pub u8);

/// 一つのチャンネルの復号の状態。
struct Channel {
    c1: i32,
    c2: i32,
    /// 次の刻み幅 (ブロックの頭の値はそのまま使い、後の値は 16 以上)。
    step: i32,
    /// 直前の標本。
    last: i16,
    /// その前の標本。
    before: i16,
}

impl Channel {
    /// 4 ビット `nibble` の標本。予測は係数との積の和の算術シフトで、刻み幅の掛け算は 32 ビットで回る。
    fn next(&mut self, nibble: u8) -> i16 {
        let product = i32::from(self.last).wrapping_mul(self.c1).wrapping_add(i32::from(self.before).wrapping_mul(self.c2));
        let signed = i32::from((nibble << 4).cast_signed() >> 4);
        let sample = i16::clamped((product >> 8).wrapping_add(signed.wrapping_mul(self.step)));
        let adapt = ADAPT.get(usize::from(nibble)).copied().absent(Absent::PastEnd, 0);
        self.step = (adapt.wrapping_mul(self.step) >> 8).max(LEAST_STEP);
        self.before = std::mem::replace(&mut self.last, sample);
        sample
    }
}

impl Block {
    /// 並んだブロック `bytes` を復号した 16 ビットの標本 (チャンネルを交互に並べる、小さい端から)。
    ///
    /// # Errors
    /// ブロックの頭の係数の番号が [`COEFFICIENTS`] に無ければ [`Unmeasured`]。
    ///
    /// # 契約
    /// - 後: ブロックごとに [`Block::frames`] 標本 @test(blocks_decode_to_their_frames)
    pub fn decode(self, channels: Channels, bytes: &[u8]) -> Result<Vec<u8>, Unmeasured> {
        let count = usize::from(channels.count());
        let mut out = Vec::new();
        for block in bytes.chunks_exact(usize::clamped(self.bytes(channels))) {
            let Some((predictors, rest)) = block.split_at_checked(count) else { continue };
            let Some((header, data)) = rest.split_at_checked(count.saturating_mul(6)) else { continue };
            let mut words = header.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two));
            let steps: Vec<i16> = words.by_ref().take(count).collect();
            let lasts: Vec<i16> = words.by_ref().take(count).collect();
            let befores: Vec<i16> = words.collect();
            let mut states = Vec::with_capacity(count);
            for (((predictor, step), last), before) in predictors.iter().zip(&steps).zip(&lasts).zip(&befores) {
                let (c1, c2) = COEFFICIENTS.get(usize::from(*predictor)).copied().ok_or(Unmeasured(*predictor))?;
                states.push(Channel { c1, c2, step: i32::from(*step), last: *last, before: *before });
            }
            out.extend(befores.iter().chain(&lasts).flat_map(|sample| sample.to_le_bytes()));
            // 上の 4 ビットが先。2 チャンネルは上が左、下が右。
            let nibbles = data.iter().flat_map(|byte| [byte >> 4, byte & 0x0F]);
            for (at, nibble) in nibbles.enumerate() {
                if let Some(channel) = at.checked_rem(count).and_then(|channel| states.get_mut(channel)) {
                    out.extend(channel.next(nibble).to_le_bytes());
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
