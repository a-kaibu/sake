//! WAVEFORMATEX の読み取りと、変換の組・大きさ・勧め。決まりは Windows 実機 (guest/acmstream.golden と guest/acmadpcm.golden) で測った。

use std::num::NonZeroU32;

use super::adpcm::{self, PAIRS};
use super::pcm::{self, Bits, Channels, Converted, Pcm};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;

#[cfg(kani)]
mod proofs;

/// WAVE_FORMAT_PCM。
pub(super) const TAG_PCM: u16 = 1;
/// WAVE_FORMAT_ADPCM。
pub(super) const TAG_MS: u16 = 2;
/// WAVE_FORMAT_DVI_ADPCM。
pub(super) const TAG_IMA: u16 = 0x11;

/// ADPCM の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Codec {
    /// IMA ADPCM (imaadp32.acm)。
    Ima,
    /// Microsoft ADPCM (msadp32.acm)。
    Ms,
}

impl Codec {
    /// 形式の番号。
    ///
    /// # 契約
    /// - 後: IMA は 0x11、Microsoft は 2 @kani(acm_adpcm_blocks)
    ///
    /// 篩型で絞らない: 二つの決まった番号を返すだけ
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn tag(self) -> u16 {
        match self {
            Codec::Ima => TAG_IMA,
            Codec::Ms => TAG_MS,
        }
    }

    /// チャンネル一つの、頭のバイト数と、頭が持つ標本の数。
    ///
    /// # 契約
    /// - 後: IMA は (4, 1)、Microsoft は (7, 2) @kani(acm_adpcm_blocks)
    #[flux_rs::spec(fn(Self) -> (u32{v: v == 4 || v == 7}, u32{v: v == 1 || v == 2}))]
    const fn head(self) -> (u32, u32) {
        match self {
            Codec::Ima => (4, 1),
            Codec::Ms => (7, 2),
        }
    }

    /// `align` バイトのブロックのフレームの数。
    ///
    /// # 契約
    /// - 拒む: 差分が無いか、IMA で二つのチャンネルの 4 バイトの組が割り切れなければ `None`
    /// - 後: 頭の標本と、4 ビットに一つの差分の数の和 @kani(acm_adpcm_blocks) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(Self, Channels, u16) -> Option<u32>)]
    pub(super) fn samples(self, channels: Channels, align: u16) -> Option<u32> {
        let (head, kept) = self.head();
        let count = channels.count();
        let codes = u32::from(align).checked_sub(head.saturating_mul(count))?;
        let whole = match self {
            Codec::Ima => codes.checked_rem(count.saturating_mul(4))? == 0,
            Codec::Ms => true,
        };
        if codes == 0 || !whole {
            return None;
        }
        codes.saturating_mul(2).checked_div(count)?.checked_add(kept)
    }

    /// WAVEFORMATEX の後ろの欄 (cbSize から) の、`samples` フレームのブロックの標準の値。
    ///
    /// # 契約
    /// - 後: IMA は (2, フレームの数)、Microsoft は (32, フレームの数, 7, 標準の係数) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: フレームの数はどの値でも (写すだけ)
    #[flux_rs::spec(fn(Self, u16) -> Vec<u8>)]
    fn extra(self, samples: u16) -> Vec<u8> {
        let mut words = match self {
            Codec::Ima => vec![2, samples],
            Codec::Ms => vec![32, samples, 7],
        };
        if self == Codec::Ms {
            for (near, far) in PAIRS {
                words.push(u16::from_le_bytes(near.to_le_bytes()));
                words.push(u16::from_le_bytes(far.to_le_bytes()));
            }
        }
        words.into_iter().flat_map(u16::to_le_bytes).collect()
    }
}

/// ADPCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Adpcm {
    /// 種類。
    codec: Codec,
    /// チャンネル。
    channels: Channels,
    /// 標本化周波数。
    rate: NonZeroU32,
    /// ブロックのバイト数。
    align: u16,
    /// ブロックのフレームの数。
    samples: u16,
    /// 平均のバイト数 (nAvgBytesPerSec)。
    average: u32,
}

impl Adpcm {
    /// ブロックが `align` バイトの標準の形式。
    ///
    /// # 契約
    /// - 拒む: ブロックの大きさが形式に合わないか、平均のバイト数が 32 ビットを越えれば `None`
    /// - 後: フレームの数を [`Codec::samples`]、平均のバイト数を周波数とブロックのバイト数の積をフレームの数で割った切り捨ての値にした形式 @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (合わなければ拒む)
    #[flux_rs::spec(fn(Codec, Channels, NonZeroU32, u16) -> Option<Adpcm>)]
    fn new(codec: Codec, channels: Channels, rate: NonZeroU32, align: u16) -> Option<Adpcm> {
        let samples = u16::try_from(codec.samples(channels, align)?).ok()?;
        let bytes = u64::from(rate.get()).checked_mul(u64::from(align))?.checked_div(u64::from(samples))?;
        Some(Adpcm { codec, channels, rate, align, samples, average: u32::try_from(bytes).ok()? })
    }

    /// WAVEFORMATEX の欄。
    ///
    /// # 契約
    /// - 後: 標本は 4 ビットで、他は形式の値 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Fields)]
    const fn fields(&self) -> Fields {
        Fields { tag: self.codec.tag(), channels: self.channels.number(), rate: self.rate.get(), average: self.average, align: self.align, bits: 4 }
    }

    /// 勧めるブロックのバイト数。
    ///
    /// # 契約
    /// - 後: チャンネル一つにつき、11025 Hz まで 256、22050 Hz まで 512、その上は 1024 @kani(acm_adpcm_blocks) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Channels, NonZeroU32) -> u16{v: 256 <= v && v <= 2048})]
    const fn suggested(channels: Channels, rate: NonZeroU32) -> u16 {
        let (one, two) = match rate.get() {
            ..=11025 => (256, 512),
            11026..=22050 => (512, 1024),
            _ => (1024, 2048),
        };
        match channels {
            Channels::Mono => one,
            Channels::Stereo => two,
        }
    }
}

/// 変換できる形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    /// PCM。
    Pcm(Pcm),
    /// ADPCM。
    Adpcm(Adpcm),
}

/// WAVEFORMATEX の頭の 16 バイトの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fields {
    /// wFormatTag。
    pub(super) tag: u16,
    /// nChannels。
    pub(super) channels: u16,
    /// nSamplesPerSec。
    pub(super) rate: u32,
    /// nAvgBytesPerSec。
    average: u32,
    /// nBlockAlign。
    align: u16,
    /// wBitsPerSample。
    pub(super) bits: u16,
}

impl Fields {
    /// 小さい端の四語から。
    ///
    /// # 契約
    /// - 後: 並びの順の欄 @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (写すだけ)
    #[flux_rs::spec(fn([u32; _]) -> Fields)]
    pub(super) const fn new([kind, rate, average, block]: [u32; 4]) -> Fields {
        let [tag_low, tag_high, channels_low, channels_high] = kind.to_le_bytes();
        let [align_low, align_high, bits_low, bits_high] = block.to_le_bytes();
        Fields {
            tag: u16::from_le_bytes([tag_low, tag_high]),
            channels: u16::from_le_bytes([channels_low, channels_high]),
            rate,
            average,
            align: u16::from_le_bytes([align_low, align_high]),
            bits: u16::from_le_bytes([bits_low, bits_high]),
        }
    }

    /// 小さい端のバイト。
    ///
    /// # 契約
    /// - 後: [`Fields::new`] が同じ欄に戻すバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(16);
        bytes.extend(self.tag.to_le_bytes());
        bytes.extend(self.channels.to_le_bytes());
        bytes.extend(self.rate.to_le_bytes());
        bytes.extend(self.average.to_le_bytes());
        bytes.extend(self.align.to_le_bytes());
        bytes.extend(self.bits.to_le_bytes());
        bytes
    }
}

/// チャンネルの数から。
///
/// # 契約
/// - 拒む: 1 と 2 の他なら `None`
/// - 後: その数 @kani(acm_pcm_shapes)
///
/// 篩型で絞らない: 数はどの値でも (外は拒む)
#[flux_rs::spec(fn(u16) -> Option<Channels>)]
pub(super) const fn channels(count: u16) -> Option<Channels> {
    match count {
        1 => Some(Channels::Mono),
        2 => Some(Channels::Stereo),
        _ => None,
    }
}

/// ビット数から。
///
/// # 契約
/// - 拒む: 8 と 16 の他なら `None`
/// - 後: その数 @kani(acm_pcm_shapes)
///
/// 篩型で絞らない: 数はどの値でも (外は拒む)
#[flux_rs::spec(fn(u16) -> Option<Bits>)]
pub(super) const fn bits(count: u16) -> Option<Bits> {
    match count {
        8 => Some(Bits::Eight),
        16 => Some(Bits::Sixteen),
        _ => None,
    }
}

impl Pcm {
    /// WAVEFORMATEX の欄。
    ///
    /// # 契約
    /// - 後: ブロックは一フレーム、平均は周波数との積 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Fields)]
    const fn fields(self) -> Fields {
        let (align, bits) = match (self.channels, self.bits) {
            (Channels::Mono, Bits::Eight) => (1, 8),
            (Channels::Mono, Bits::Sixteen) => (2, 16),
            (Channels::Stereo, Bits::Eight) => (2, 8),
            (Channels::Stereo, Bits::Sixteen) => (4, 16),
        };
        Fields { tag: TAG_PCM, channels: self.channels.number(), rate: self.rate.get(), average: self.rate.get().wrapping_mul(self.frame()), align, bits }
    }
}

impl Format {
    /// 形式のバイト。PCM は 16 バイト、ADPCM は cbSize と後ろの欄まで。
    ///
    /// # 契約
    /// - 後: 標準の形式のバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn bytes(&self) -> Vec<u8> {
        match self {
            Format::Pcm(pcm) => pcm.fields().bytes(),
            Format::Adpcm(adpcm) => {
                let mut bytes = adpcm.fields().bytes();
                bytes.extend(adpcm.codec.extra(adpcm.samples));
                bytes
            }
        }
    }

    /// 欄 `fields` の PCM。
    ///
    /// # 契約
    /// - 拒む: 1・2 チャンネル、0 でない周波数、8・16 ビット、合ったブロックと平均でなければ `None`
    /// - 後: その PCM @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Fields) -> Option<Format>)]
    fn pcm(fields: &Fields) -> Option<Format> {
        let pcm = Pcm { channels: channels(fields.channels)?, rate: NonZeroU32::new(fields.rate)?, bits: bits(fields.bits)? };
        (pcm.fields() == *fields).then_some(Format::Pcm(pcm))
    }

    /// `addr` の WAVEFORMATEX を読む。
    ///
    /// # 契約
    /// - 拒む: 読めない形式か、[`super::driver::known`] の他の駆動部の形式か、標準と平均のバイト数だけが違う Microsoft ADPCM なら `End`
    /// - 後: 標準の形式。IMA の平均のバイト数はどの値でもよい。他の欄が合わないか、どの駆動部も知らない形式なら `None` @test(sake::guests acmstream::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
    #[flux_rs::spec(fn(&mut Ctx<super::Msacm32>, &str, u32) -> Result<Option<Format>, End>)]
    pub(super) fn read(ctx: &mut Ctx<'_, '_, super::Msacm32>, api: &'static str, addr: u32) -> Result<Option<Format>, End> {
        let words: [u32; 4] = abi::read_value(ctx.process(), ctx.env(), Va::new(addr)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
        let fields = Fields::new(words);
        let codec = match fields.tag {
            TAG_PCM => return Ok(Format::pcm(&fields)),
            TAG_IMA => Codec::Ima,
            TAG_MS => Codec::Ms,
            tag if super::driver::known(tag) => return Err(unsupported(api, Msacm32Case::OtherCodec)),
            _ => return Ok(None),
        };
        let standard = channels(fields.channels).zip(NonZeroU32::new(fields.rate)).and_then(|(channels, rate)| Adpcm::new(codec, channels, rate, fields.align));
        let Some(adpcm) = standard else { return Ok(None) };
        let (own, extra) = (adpcm.fields(), codec.extra(adpcm.samples));
        let got = abi::read_vec(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(16)), extra.len()).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
        if got != extra || (Fields { average: own.average, ..fields }) != own {
            return Ok(None);
        }
        if codec == Codec::Ms && fields.average != own.average {
            return Err(unsupported(api, Msacm32Case::OtherAverage));
        }
        Ok(Some(Format::Adpcm(adpcm)))
    }

    /// `codec` と違う種類の ADPCM か。
    ///
    /// # 契約
    /// - 後: PCM と同じ種類なら偽 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Codec) -> bool)]
    pub(super) fn other_codec(&self, codec: Codec) -> bool {
        match self {
            Format::Pcm(_) => false,
            Format::Adpcm(adpcm) => adpcm.codec != codec,
        }
    }

    /// 勧める PCM のチャンネルは合うが周波数が合わないときの、書き残すチャンネルの数。
    ///
    /// # 契約
    /// - 拒む: ADPCM から、チャンネルが元と同じで周波数の違う PCM を求めたのでなければ `None`
    /// - 後: 元のチャンネルの数 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Wanted) -> Option<u16{n: 1 <= n && n <= 2}>)]
    pub(super) fn left_behind(&self, wanted: &Wanted) -> Option<u16> {
        let (Format::Adpcm(own), None) = (self, wanted.codec) else { return None };
        let count = own.channels.number();
        let same = wanted.channels.is_none_or(|channels| channels == count);
        let other = wanted.rate.is_some_and(|rate| rate != own.rate.get());
        (same && other).then_some(count)
    }

    /// 勧める形式。`wanted` は、呼び手が決めた欄 (決めていない欄は `None`)。
    ///
    /// # 契約
    /// - 拒む: 組の変換が無ければ `None`
    /// - 後: 決めていない欄を元の形式と同じにした形式。ADPCM は 16 ビットにし、PCM への勧めのほかは標準のブロック @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Wanted) -> Option<Format>)]
    pub(super) fn suggest(&self, wanted: &Wanted) -> Option<Format> {
        let (own, rate, depth) = match self {
            Format::Pcm(pcm) => (pcm.channels, pcm.rate, pcm.bits),
            Format::Adpcm(adpcm) => (adpcm.channels, adpcm.rate, Bits::Sixteen),
        };
        let to = match wanted.codec {
            None => Format::Pcm(Pcm {
                channels: wanted.channels.map_or(Some(own), channels)?,
                rate: wanted.rate.map_or(Some(rate), NonZeroU32::new)?,
                bits: wanted.bits.map_or(Some(depth), bits)?,
            }),
            Some(codec) => Format::Adpcm(Adpcm::new(codec, own, rate, Adpcm::suggested(own, rate))?),
        };
        Conversion::new(self, &to).map(|_| to)
    }
}

/// acmFormatSuggest で呼び手が決めた欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wanted {
    /// ADPCM の種類 (`None` は PCM)。
    pub(super) codec: Option<Codec>,
    /// nChannels。
    pub(super) channels: Option<u16>,
    /// nSamplesPerSec。
    pub(super) rate: Option<u32>,
    /// wBitsPerSample。
    pub(super) bits: Option<u16>,
}

/// 開いた流れの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Conversion {
    /// PCM から PCM。
    Pcm {
        /// 元。
        from: Pcm,
        /// 先。
        to: Pcm,
    },
    /// ADPCM から PCM。
    Decode {
        /// 元。
        from: Adpcm,
        /// 先。
        to: Pcm,
    },
    /// PCM から ADPCM。
    Encode,
}

impl Conversion {
    /// `from` から `to`。
    ///
    /// # 契約
    /// - 拒む: ADPCM どうしか、ADPCM と PCM でチャンネルか周波数が違えば `None`
    /// - 後: その組の変換 @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Format, &Format) -> Option<Conversion>)]
    pub(super) fn new(from: &Format, to: &Format) -> Option<Conversion> {
        match (*from, *to) {
            (Format::Pcm(from), Format::Pcm(to)) => Some(Conversion::Pcm { from, to }),
            (Format::Adpcm(from), Format::Pcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Decode { from, to }),
            (Format::Pcm(from), Format::Adpcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Encode),
            (Format::Adpcm(_), Format::Adpcm(_)) => None,
        }
    }

    /// 別のファイルの駆動部が変換するか。msacm32.dll の中にある PCM どうしの変換だけが、最後のエラーを変えない。
    ///
    /// # 契約
    /// - 後: PCM どうしなら偽 @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn by_codec(&self) -> bool {
        match self {
            Conversion::Pcm { .. } => false,
            Conversion::Decode { .. } | Conversion::Encode => true,
        }
    }

    /// PCM の組と ADPCM の 16 ビットへの復号の他を、測っていない変換として止める。
    ///
    /// # 契約
    /// - 拒む: ADPCM への圧縮か、8 ビットへの復号なら `api` の `End`
    /// - 後: 測った変換
    #[flux_rs::spec(fn(&Self, &str) -> Result<(), End>)]
    pub(super) fn measured(&self, api: &'static str) -> Result<(), End> {
        match self {
            Conversion::Pcm { .. } | Conversion::Decode { to: Pcm { bits: Bits::Sixteen, .. }, .. } => Ok(()),
            Conversion::Decode { to: Pcm { bits: Bits::Eight, .. }, .. } => Err(unsupported(api, Msacm32Case::DecodeToEightBits)),
            Conversion::Encode => Err(unsupported(api, Msacm32Case::EncodeAdpcm)),
        }
    }

    /// 元の `bytes` バイトに要る先のバイト数。
    ///
    /// # 契約
    /// - 拒む: 元の一つのまとまり (PCM は一フレーム、ADPCM は一ブロック) に満たないか、32 ビットを越えれば `None`
    /// - 後: 端数のブロックも一つに数えた大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn forward(&self, bytes: u32) -> Option<u32> {
        match self {
            Conversion::Pcm { from, to } => pcm::size(*from, *to, bytes),
            Conversion::Decode { from, to } => {
                let align = u32::from(from.align);
                if bytes < align {
                    return None;
                }
                bytes.checked_next_multiple_of(align)?.checked_div(align)?.checked_mul(u32::from(from.samples).checked_mul(to.frame())?)
            }
            Conversion::Encode => None,
        }
    }

    /// 先の `bytes` バイトを満たす元のバイト数。
    ///
    /// # 契約
    /// - 拒む: 先の一つのまとまり (PCM は一フレーム、ADPCM の復号は一ブロックの標本) に満たないか、32 ビットを越えれば `None`
    /// - 後: PCM は切り上げたフレーム、ADPCM は収まる全てのブロックの大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (足りなければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<u32>)]
    pub(super) fn backward(&self, bytes: u32) -> Option<u32> {
        match self {
            Conversion::Pcm { from, to } => pcm::size(*to, *from, bytes),
            Conversion::Decode { from, to } => match bytes.checked_div(u32::from(from.samples).checked_mul(to.frame())?)? {
                0 => None,
                blocks => blocks.checked_mul(u32::from(from.align)),
            },
            Conversion::Encode => None,
        }
    }

    /// `source` を変換する。出力は `room` バイトまで。`whole` なら元の全てのブロックだけを使う (ACM_STREAMCONVERTF_BLOCKALIGN)。
    ///
    /// # 契約
    /// - 拒む: ADPCM への圧縮か、大きさが 32 ビットを越えれば `None`
    /// - 後: PCM は [`pcm::convert`]。ADPCM は頭から順のブロックの標本で、頭の壊れたブロックがあれば、その前までを書いて 0 バイトと答える @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足りないブロックの扱いは形式が決める)
    #[flux_rs::spec(fn(&Self, &[u8], u32, bool) -> Option<Converted>)]
    pub(super) fn convert(&self, source: &[u8], room: u32, whole: bool) -> Option<Converted> {
        match self {
            Conversion::Pcm { from, to } => pcm::convert(*from, *to, source, room),
            Conversion::Decode { from, to } => from.decode(*to, source, room, whole),
            Conversion::Encode => None,
        }
    }
}

impl Adpcm {
    /// `source` のブロックを復号する。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: IMA は足りない最後のブロックを使ったことにして捨て、Microsoft は頭があれば復号する。収まらない標本は捨て、IMA は一フレームの単位、Microsoft は一つの標本の単位で切る @test(sake::guests acmadpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足りないブロックの扱いは形式が決める)
    #[flux_rs::spec(fn(&Self, Pcm, &[u8], u32, bool) -> Option<Converted>)]
    fn decode(&self, to: Pcm, source: &[u8], room: u32, whole: bool) -> Option<Converted> {
        let align = usize::from(self.align).max(1);
        let blocks = source.chunks_exact(align);
        let source = if whole { source.strip_suffix(blocks.remainder()).unwrap_or(source) } else { source };
        let used = u32::try_from(source.len()).ok()?;
        let unit = match self.codec {
            Codec::Ima => to.frame(),
            Codec::Ms => 2,
        };
        let limit = host_len(room.checked_rem(unit).map_or(0, |over| room.saturating_sub(over)));
        let head = host_len(self.channels.count().saturating_mul(7));
        let mut bytes = Vec::new();
        for block in source.chunks(align) {
            let samples = match self.codec {
                Codec::Ima if block.len() < align => break,
                Codec::Ms if block.len() < head => break,
                Codec::Ima => adpcm::ima(self.channels, block),
                Codec::Ms => adpcm::ms(self.channels, block),
            };
            let Some(samples) = samples else {
                bytes.truncate(limit);
                return Some(Converted { used, bytes, wrote: 0 });
            };
            for level in samples {
                pcm::push(&mut bytes, to.bits, level);
            }
        }
        bytes.truncate(limit);
        let wrote = u32::try_from(bytes.len()).ok()?;
        Some(Converted { used, bytes, wrote })
    }
}
