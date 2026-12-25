//! 音の復号 (ISO/IEC 11172-3 の層 II): フレームごとに 1 チャンネル 1152 個の標本を出す。
//!
//! Windows の復号器は全てを単精度で計算し、丸めの差が標本に残る。同じ標本を出すために、係数の丸めと足す順まで同じに
//! する (docs/measured/mpeg1.md)。合成は [`synthesis`] にある。

mod synthesis;

use sake_save::Save;
use crate::Broken;
use crate::bits::Bits;
use crate::system::{Payload, Ticks};
use self::synthesis::{Kernel, Synthesis, decimal};

/// 1 フレームの 1 チャンネルの標本の数。
pub const FRAME_SAMPLES: usize = 1152;

/// 副帯域の数。
const BANDS: usize = 32;

/// ビットレート (kbit/s)、符号 1〜14 の順 (2.4.2.3 節の層 II)。
const BIT_RATES: [u32; 14] = [32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
/// 標本の速さ (Hz)、符号の順。
const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 32_000];

/// 層 II の量子化 (表 3-B.4)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Steps {
    /// 段の数。
    levels: u16,
    /// 一つの符号のビット数。
    bits: u32,
    /// 三つの標本を一つの符号に詰めるか。
    grouped: bool,
}

impl Steps {
    /// 倍率の符号 `scale` (6 ビット) での 1 段の大きさ (16 ビットの標本の単位)。
    ///
    /// # 契約
    /// - 後: 65536 / 段の数 * 2^(1 - `scale`/3) (表 3-B.1) を小数 9 桁に丸めた大きさ。予約の符号 63 は 0 @test(scales_fall_by_a_third_of_a_power)
    ///
    /// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
    fn unit(self, scale: u32) -> f32 {
        let base = match scale % 3 {
            _ if scale >= 63 => return 0.0,
            0 => 2.0,
            1 => 1.587_401_051_968_199_4,
            _ => 1.259_921_049_894_873_2,
        };
        // 段の数を覆う 2 の冪で割った (1 に近い) 大きさを丸めてから、標本の単位へ戻す。
        let cover = f64::from(u32::from(self.levels).next_power_of_two());
        decimal(base / f64::from(1_u32.wrapping_shl(scale / 3)) * cover / f64::from(self.levels)) * decimal(65_536.0 / cover)
    }

    /// 中央の段から `code` 番目の段までの段の数。
    ///
    /// # 契約
    /// - 後: `code` - (段の数 - 1) / 2 @test(frames_decode_to_the_measured_samples)
    ///
    /// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
    fn centred(self, code: u16) -> f32 {
        f32::from(code) - f32::from(self.levels / 2)
    }
}

/// `bits` ビットに三つを詰めた `levels` 段。
///
/// # 契約
/// - 後: 詰めた量子化 @test(frames_decode_to_the_measured_samples)
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
const fn grouped(levels: u16, bits: u32) -> Steps {
    Steps { levels, bits, grouped: true }
}

/// 一つずつの `levels` 段 (2^`bits` - 1)。
///
/// # 契約
/// - 後: 詰めない量子化 @test(frames_decode_to_the_measured_samples)
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
const fn single(levels: u16, bits: u32) -> Steps {
    Steps { levels, bits, grouped: false }
}

/// 全ての量子化 (表 3-B.4)、粗い順。
const S3: Steps = grouped(3, 5);
const S5: Steps = grouped(5, 7);
const S7: Steps = single(7, 3);
const S9: Steps = grouped(9, 10);
const S15: Steps = single(15, 4);
const S31: Steps = single(31, 5);
const S63: Steps = single(63, 6);
const S127: Steps = single(127, 7);
const S255: Steps = single(255, 8);
const S511: Steps = single(511, 9);
const S1023: Steps = single(1023, 10);
const S2047: Steps = single(2047, 11);
const S4095: Steps = single(4095, 12);
const S8191: Steps = single(8191, 13);
const S16383: Steps = single(16_383, 14);
const S32767: Steps = single(32_767, 15);
const S65535: Steps = single(65_535, 16);

/// 一つの副帯域の、割り当ての符号 (1 から) の量子化。符号のビット数は (数 + 1) の 2 の対数。
type Choices = &'static [Steps];

/// 副帯域ごとの量子化の選び方 (表 3-B.2)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Layout {
    /// 表 3-B.2a (27 個の副帯域)。
    #[save(1)]
    A,
    /// 表 3-B.2b (30 個)。
    #[save(2)]
    B,
    /// 表 3-B.2c (8 個)。
    #[save(3)]
    C,
    /// 表 3-B.2d (12 個)。
    #[save(4)]
    D,
}

impl Layout {
    /// 表の中身: (選び方, 続く副帯域の数)。
    const fn choices(self) -> &'static [(Choices, usize)] {
        match self {
            Layout::A => &[(FINE, 3), (MIDDLE, 8), (COARSE, 12), (COARSEST, 4)],
            Layout::B => &[(FINE, 3), (MIDDLE, 8), (COARSE, 12), (COARSEST, 7)],
            Layout::C => &[(NARROW, 2), (NARROWEST, 6)],
            Layout::D => &[(NARROW, 2), (NARROWEST, 10)],
        }
    }
}

/// 高いビットレートの低い副帯域。
const FINE: Choices = &[S3, S7, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S16383, S32767, S65535];
/// 高いビットレートの中の副帯域。
const MIDDLE: Choices = &[S3, S5, S7, S9, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S65535];
/// 高いビットレートの高い副帯域。
const COARSE: Choices = &[S3, S5, S7, S9, S15, S31, S65535];
/// 高いビットレートの最も高い副帯域。
const COARSEST: Choices = &[S3, S5, S65535];
/// 低いビットレートの低い副帯域。
const NARROW: Choices = &[S3, S5, S9, S15, S31, S63, S127, S255, S511, S1023, S2047, S4095, S8191, S16383, S32767];
/// 低いビットレートのほかの副帯域。
const NARROWEST: Choices = &[S3, S5, S9, S15, S31, S63, S127];

/// 音のチャンネル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Channels {
    /// 一つ。
    #[save(1)]
    One,
    /// 二つ (左と右)。
    #[save(2)]
    Two,
}

/// フレームのヘッダ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Header {
    /// 標本の速さ (Hz)。
    #[save(1)]
    pub rate: u32,
    /// チャンネル。
    #[save(2)]
    pub channels: Channels,
    /// フレームのバイト数 (ヘッダを含む)。
    #[save(3)]
    size: usize,
    #[save(4)]
    layout: Layout,
    /// 二つのチャンネルが別々の標本を持つ副帯域の数。
    #[save(5)]
    separate: usize,
}

impl Header {
    /// フレームの頭 (同期の 12 ビットから) を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]、層 II でないか、値が予約か自由な書式なら [`Broken::Header`]
    /// - 後: 大きさと量子化の選び方の決まったヘッダ @test(frames_decode_to_the_measured_samples)
    /// - 変える: bits
    /// - 失敗: 変えうる bits — 読めた所まで進む
    fn read(bits: &mut Bits<'_>) -> Result<Header, Broken> {
        // 同期 12 ビット、MPEG-1 の印、層 II (10)。
        if bits.take(15)? != 0x7ffe {
            return Err(Broken::Header);
        }
        let checked = !bits.flag()?;
        let pick = |code: u32, list: &[u32]| usize::try_from(code).ok().and_then(|code| list.get(code).copied()).ok_or(Broken::Header);
        let kilobits = pick(bits.take(4)?.checked_sub(1).ok_or(Broken::Header)?, &BIT_RATES)?;
        let rate = pick(bits.take(2)?, &SAMPLE_RATES)?;
        let padding = bits.take(1)?;
        bits.skip(1)?;
        let (mode, extension) = (bits.take(2)?, bits.take(2)?);
        // 著作権・原本・強調。
        bits.skip(4)?;
        if checked {
            bits.skip(16)?;
        }
        let channels = if mode == 3 { Channels::One } else { Channels::Two };
        let separate = match mode {
            1 => usize::try_from(extension).map_err(|_| Broken::Header)?.saturating_add(1).saturating_mul(4),
            _ => BANDS,
        };
        let each = if channels == Channels::Two { kilobits / 2 } else { kilobits };
        let layout = match (each, rate) {
            (..=48, 32_000) => Layout::D,
            (..=48, _) => Layout::C,
            (..=80, _) | (_, 48_000) => Layout::A,
            _ => Layout::B,
        };
        let size = kilobits.saturating_mul(144_000).checked_div(rate).ok_or(Broken::Header)?.saturating_add(padding);
        Ok(Header { rate, channels, size: usize::try_from(size).map_err(|_| Broken::Header)?, layout, separate })
    }
}

/// 一つの副帯域の一つのチャンネルの、割り当てと倍率。
#[derive(Clone, Copy, Debug)]
struct Band {
    steps: Option<Steps>,
    /// フレームの三分の一ごとの、符号の 1 段の大きさ。
    units: [f32; 3],
}

/// 二つのチャンネルの組。
type Pair<T> = [T; 2];

/// フレームの逆量子化した標本: チャンネル、時刻 (36)、副帯域。
type Subbands = Pair<Vec<[f32; BANDS]>>;

/// 音の復号器。
#[derive(Clone, Debug, Save)]
pub struct Audio {
    #[save(1)]
    stream: Vec<u8>,
    /// 次のフレームの位置。
    #[save(2)]
    at: usize,
    #[save(3)]
    header: Header,
    #[save(4)]
    synthesis: Pair<Synthesis>,
    #[save(skip = Kernel::new())]
    kernel: Kernel,
}

impl Audio {
    /// 要素ストリーム `stream` の復号器。
    ///
    /// # 契約
    /// - 拒む: フレームの頭で始まらなければ [`Broken`]
    /// - 後: まだ一つも標本を出していない復号器 @test(frames_decode_to_the_measured_samples)
    ///
    /// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
    pub fn open(stream: Vec<u8>) -> Result<Audio, Broken> {
        let header = Header::read(&mut Bits::new(&stream))?;
        Ok(Audio { stream, at: 0, header, synthesis: [Synthesis::new(), Synthesis::new()], kernel: Kernel::new() })
    }

    /// 最初のフレームのヘッダ。
    ///
    /// # 契約
    /// - 後: 開いたときに読んだ内容 @test(frames_decode_to_the_measured_samples)
    #[must_use]
    pub const fn header(&self) -> &Header {
        &self.header
    }

    /// 要素ストリームの続きを渡す。使い終えた中身は捨てる。
    ///
    /// # 契約
    /// - 後: [`Audio::next_frame`] が続きを読む @test(pieces_decode_to_the_same_samples)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (溜めるだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub fn feed(&mut self, data: &[u8]) {
        self.stream.drain(..self.at.min(self.stream.len()));
        self.at = 0;
        self.stream.extend_from_slice(data);
    }

    /// 渡されて、まだ読んでいないバイト数。
    ///
    /// # 契約
    /// - 後: 次のフレームの位置の後の長さ @test(pieces_decode_to_the_same_samples)
    ///
    /// 篩型で絞らない: 長さはどの値でも (数えるだけ)
    #[must_use]
    pub const fn unread(&self) -> usize {
        self.stream.len().saturating_sub(self.at)
    }

    /// 次のフレームの標本 (二つのチャンネルなら左・右の順に並べる)。残りがフレームに足りなければ `None` で、続きを渡せば続ける。
    ///
    /// # 契約
    /// - 拒む: フレームが仕様の外か、速さやチャンネルが途中で変われば [`Broken`]
    /// - 後: チャンネルごとに [`FRAME_SAMPLES`] 個の標本 @test(frames_decode_to_the_measured_samples)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む @test(broken_streams_are_refused_without_panicking)
    ///
    /// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<i16>>, Broken>)]
    pub fn next_frame(&mut self) -> Result<Option<Vec<i16>>, Broken> {
        let rest = self.stream.get(self.at..).ok_or(Broken::Cut)?;
        // 誤り検査のあるヘッダは 6 バイト。
        if rest.len() < 6 {
            return Ok(None);
        }
        let header = Header::read(&mut Bits::new(rest))?;
        if (header.rate, header.channels) != (self.header.rate, self.header.channels) {
            return Err(Broken::Header);
        }
        let Some(frame) = rest.get(..header.size) else { return Ok(None) };
        let mut bits = Bits::new(frame);
        let header = Header::read(&mut bits)?;
        let bands = read_bands(&mut bits, &header)?;
        let subbands = read_samples(&mut bits, &header, &bands)?;
        self.at = self.at.saturating_add(header.size);
        let [left, right] = &mut self.synthesis;
        let [first, second] = &subbands;
        let left = first.iter().map(|values| left.step(values, &self.kernel));
        Ok(Some(match header.channels {
            Channels::One => left.flatten().collect(),
            Channels::Two => {
                let right = second.iter().map(|values| right.step(values, &self.kernel));
                left.zip(right).flat_map(|(left, right)| left.into_iter().zip(right)).flat_map(|(left, right)| [left, right]).collect()
            }
        }))
    }
}

/// 組 `payloads` の音の終わりの時刻: 最後に書かれた時刻に、その組から後で始まる全てのフレームの長さを足したもの。
///
/// 組の時刻は、その組で始まる最初のフレームのもの (ISO/IEC 11172-1 の 2.4.4.3 節)。
///
/// # 契約
/// - 拒む: 時刻が一つも無いか、その組からフレームが続けて並んでいなければ `None`
/// - 後: 終わりの時刻 (90 kHz の端数は切り捨てる)。終わりまで揃わないフレームは数えない @test(the_sound_ends_after_its_last_frame)
///
/// 篩型で絞らない: 組はどの長さでも (読むだけ)
#[must_use]
pub fn sound_end(payloads: &[Payload]) -> Option<Ticks> {
    let last = payloads.iter().rposition(|payload| payload.start.is_some())?;
    let from = payloads.get(last..)?;
    let data: Vec<u8> = from.iter().flat_map(|payload| payload.data.iter().copied()).collect();
    let first = from.first()?;
    let (frames, rate) = (0..first.data.len()).find_map(|at| run_of_frames(data.get(at..)?))?;
    let samples = frames.checked_mul(u64::try_from(FRAME_SAMPLES).ok()?)?;
    first.start?.after(samples.checked_mul(90_000)?.checked_div(u64::from(rate))?)
}

/// `data` の初めから終わりまで続けて並ぶフレームの数と、標本の速さ。
///
/// # 契約
/// - 拒む: 初めがフレームの頭でないか、途中でフレームの頭の並びが切れれば `None`
/// - 後: 終わりまで揃ったフレームの数 (1 以上) @test(the_sound_ends_after_its_last_frame)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn run_of_frames(data: &[u8]) -> Option<(u64, u32)> {
    let mut rest = data;
    let mut frames = 0_u64;
    let mut rate = None;
    // 誤り検査のあるヘッダは 6 バイト。
    while rest.len() >= 6 {
        let header = Header::read(&mut Bits::new(rest)).ok()?;
        if *rate.get_or_insert(header.rate) != header.rate {
            return None;
        }
        let Some(after) = rest.get(header.size..) else { break };
        rest = after;
        frames = frames.saturating_add(1);
    }
    if frames == 0 { None } else { rate.map(|rate| (frames, rate)) }
}

/// 副帯域ごとの割り当てと倍率を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、割り当てが表に無ければ [`Broken::Code`]
/// - 後: 使う副帯域の数の組。一つのチャンネルなら二つ目は使わない @test(frames_decode_to_the_measured_samples)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
fn read_bands(bits: &mut Bits<'_>, header: &Header) -> Result<Vec<Pair<Band>>, Broken> {
    let two = header.channels == Channels::Two;
    let mut bands = Vec::with_capacity(BANDS);
    for (index, choices) in header.layout.choices().iter().flat_map(|&(choices, count)| std::iter::repeat_n(choices, count)).enumerate() {
        let first = read_allocation(bits, choices)?;
        let second = if two && index < header.separate { read_allocation(bits, choices)? } else { first };
        bands.push([first, second].map(|steps| Band { steps, units: [0.0; 3] }));
    }
    let channels = if two { 2 } else { 1 };
    let mut patterns = Vec::with_capacity(BANDS.saturating_mul(2));
    for band in bands.iter().flat_map(|pair| pair.iter().take(channels)) {
        patterns.push(if band.steps.is_some() { bits.take(2)? } else { 0 });
    }
    for (band, pattern) in bands.iter_mut().flat_map(|pair| pair.iter_mut().take(channels)).zip(patterns) {
        let Some(steps) = band.steps else { continue };
        let mut read = || Ok(steps.unit(bits.take(6)?));
        let first = read()?;
        band.units = match pattern {
            0 => [first, read()?, read()?],
            1 => [first, first, read()?],
            2 => [first; 3],
            _ => {
                let second = read()?;
                [first, second, second]
            }
        };
    }
    Ok(bands)
}

/// 割り当ての符号を読む。0 は標本なし。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、表に無ければ [`Broken::Code`]
/// - 後: 選ばれた量子化 @test(frames_decode_to_the_measured_samples)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
fn read_allocation(bits: &mut Bits<'_>, choices: Choices) -> Result<Option<Steps>, Broken> {
    let width = u32::try_from(choices.len()).map_err(|_| Broken::Code)?.count_ones();
    let Some(index) = bits.take(width)?.checked_sub(1) else { return Ok(None) };
    let index = usize::try_from(index).map_err(|_| Broken::Code)?;
    choices.get(index).copied().map(Some).ok_or(Broken::Code)
}

/// 標本の符号を読んで逆量子化する。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: チャンネルごとに 36 個の時刻の副帯域の値 @test(frames_decode_to_the_measured_samples)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Bits, &Header, &[Pair<Band>]) -> Result<Subbands, Broken>)]
fn read_samples(bits: &mut Bits<'_>, header: &Header, bands: &[Pair<Band>]) -> Result<Subbands, Broken> {
    let mut subbands = [vec![[0.0; BANDS]; 36], vec![[0.0; BANDS]; 36]];
    let [left, right] = &mut subbands;
    let two = header.channels == Channels::Two;
    let times = left.as_chunks_mut::<3>().0.iter_mut().zip(right.as_chunks_mut::<3>().0);
    // 三分の一ごとに倍率が変わり、その中に三つ組が四回ある。
    for (group, (left, right)) in times.enumerate() {
        let part = group / 4;
        for (index, [first, second]) in bands.iter().enumerate() {
            let codes = read_codes(bits, first.steps)?;
            store(left, index, first, part, codes)?;
            if two {
                let codes = if index < header.separate { read_codes(bits, second.steps)? } else { codes };
                store(right, index, second, part, codes)?;
            }
        }
    }
    Ok(subbands)
}

/// 三つ組の符号を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: 三つの段。標本なしなら 0 @test(frames_decode_to_the_measured_samples)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Bits, Option<Steps>) -> Result<[u16; _], Broken>)]
fn read_codes(bits: &mut Bits<'_>, steps: Option<Steps>) -> Result<[u16; 3], Broken> {
    let Some(steps) = steps else { return Ok([0; 3]) };
    let mut code = || u16::try_from(bits.take(steps.bits)?).map_err(|_| Broken::Code);
    if !steps.grouped {
        return Ok([code()?, code()?, code()?]);
    }
    let split = |value: u16| value.checked_rem(steps.levels).zip(value.checked_div(steps.levels)).ok_or(Broken::Code);
    let (first, rest) = split(code()?)?;
    let (second, rest) = split(rest)?;
    // 27・125・729 以上の符号は仕様に無く、Windows の復号器は三つ目も剰余で読む。
    let (third, _) = split(rest)?;
    Ok([first, second, third])
}

/// 三つ組を副帯域 `index` に入れる。
///
/// # 契約
/// - 拒む: 副帯域が 32 以上なら [`Broken::Code`]
/// - 後: 中央の段からの段の数に、1 段の大きさを掛けた値 @test(frames_decode_to_the_measured_samples)
/// - 変える: times
/// - 失敗: 変えうる times — 読めた所まで進む
///
/// 篩型で絞らない: 符号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut [[f32; _]; _], usize, &Band, usize, [u16; _]) -> Result<(), Broken>)]
fn store(times: &mut [[f32; BANDS]; 3], index: usize, band: &Band, part: usize, codes: [u16; 3]) -> Result<(), Broken> {
    let Some(steps) = band.steps else { return Ok(()) };
    let unit = band.units.get(part).ok_or(Broken::Code)?;
    for (time, code) in times.iter_mut().zip(codes) {
        *time.get_mut(index).ok_or(Broken::Code)? = steps.centred(code) * unit;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
