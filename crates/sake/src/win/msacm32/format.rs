//! WAVEFORMATEX の読み取りと、変換の組・大きさ・勧め。決まりは Windows 実機 (guest/acmstream.golden と guest/acmadpcm.golden) で測った。

use std::num::NonZeroU32;

use super::adpcm::{self, Care, PAIRS, Strides};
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
/// WAVE_FORMAT_ALAW・WAVE_FORMAT_MULAW・WAVE_FORMAT_GSM610・WAVE_FORMAT_MPEGLAYER3。
pub(super) const TAG_ALAW: u16 = 6;
pub(super) const TAG_ULAW: u16 = 7;
pub(super) const TAG_GSM: u16 = 0x31;
pub(super) const TAG_MPEG: u16 = 0x55;

/// IMA ADPCM の駆動部が実時間で間に合うとする、一秒の標本の数の上限 (二つのチャンネルの 44100 Hz)。
const IMA_SAMPLES: u32 = 88200;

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
    pub(super) const fn tag(self) -> u16 {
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

    /// 実時間の流れで間に合うとする形式か。
    ///
    /// # 契約
    /// - 後: IMA は一秒の標本 (チャンネルの数と周波数の積) が [`IMA_SAMPLES`] まで、Microsoft はいつも真 @kani(acm_adpcm_prompt) @test(sake::guests acmrates::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Channels, NonZeroU32) -> bool)]
    const fn prompt(self, channels: Channels, rate: NonZeroU32) -> bool {
        match self {
            Codec::Ima => rate.get().saturating_mul(channels.count()) <= IMA_SAMPLES,
            Codec::Ms => true,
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
    pub(super) const fn fields(&self) -> Fields {
        Fields { tag: self.codec.tag(), channels: self.channels.number(), rate: self.rate.get(), average: self.average, align: self.align, bits: 4 }
    }

    /// 勧める標準の形式。
    ///
    /// # 契約
    /// - 拒む: 平均のバイト数が 32 ビットを越えれば `None`
    /// - 後: ブロックが [`Adpcm::suggested`] の標準の形式 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Codec, Channels, NonZeroU32) -> Option<Adpcm>)]
    pub(super) fn standard(codec: Codec, channels: Channels, rate: NonZeroU32) -> Option<Adpcm> {
        Adpcm::new(codec, channels, rate, Adpcm::suggested(channels, rate))
    }

    /// チャンネル。
    ///
    /// # 契約
    /// - 後: 形式の値 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Channels)]
    pub(super) const fn channels(&self) -> Channels {
        self.channels
    }

    /// 形式のバイト。cbSize と後ろの欄まで。
    ///
    /// # 契約
    /// - 後: 標準の形式のバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: バイトはどの値でも (並べるだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut bytes = self.fields().bytes();
        bytes.extend(self.codec.extra(self.samples));
        bytes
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
    pub(super) average: u32,
    /// nBlockAlign。
    pub(super) align: u16,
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

    /// 標準の PCM の欄。
    ///
    /// # 契約
    /// - 後: ブロックは一フレームのバイト数、平均はそれと周波数の (32 ビットで回る) 積 @kani(acm_pcm_shapes) @test(sake::guests acmpcm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 周波数はどの値でも (0 も勧める)
    #[flux_rs::spec(fn(Channels, u32, Bits) -> Fields)]
    pub(super) const fn pcm(channels: Channels, rate: u32, bits: Bits) -> Fields {
        let (align, frame, bits) = match (channels, bits) {
            (Channels::Mono, Bits::Eight) => (1, 1, 8),
            (Channels::Mono, Bits::Sixteen) => (2, 2, 16),
            (Channels::Stereo, Bits::Eight) => (2, 2, 8),
            (Channels::Stereo, Bits::Sixteen) => (4, 4, 16),
        };
        Fields { tag: TAG_PCM, channels: channels.number(), rate, average: rate.wrapping_mul(frame), align, bits }
    }

    /// 小さい端のバイト。
    ///
    /// # 契約
    /// - 後: [`Fields::new`] が同じ欄に戻すバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn bytes(&self) -> Vec<u8> {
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
    /// 標準の WAVEFORMATEX の欄。
    ///
    /// # 契約
    /// - 後: [`Fields::pcm`] の欄 @test(sake::guests acmpcm::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Fields)]
    const fn fields(self) -> Fields {
        Fields::pcm(self.channels, self.rate.get(), self.bits)
    }
}

/// sake が変換をする種類か。
///
/// # 契約
/// - 後: PCM と二つの ADPCM なら真 @test(sake::guests acmuser::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) fn converted(tag: u32) -> bool {
    [TAG_PCM, TAG_IMA, TAG_MS].iter().any(|known| u32::from(*known) == tag)
}

impl Format {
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
            tag if super::driver::every().iter().any(|(_, driver)| driver.handles(tag)) => return Err(unsupported(api, Msacm32Case::OtherCodec)),
            _ => return Ok(None),
        };
        let standard = channels(fields.channels).zip(NonZeroU32::new(fields.rate)).and_then(|(channels, rate)| Adpcm::new(codec, channels, rate, fields.align));
        let Some(adpcm) = standard else { return Ok(None) };
        let (own, extra) = (adpcm.fields(), codec.extra(adpcm.samples));
        let got = abi::read_vec(ctx.process(), ctx.env(), Va::new(addr.wrapping_add(16)), extra.len()).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
        if got != extra || (Fields { average: own.average, ..fields }) != own {
            return Ok(None);
        }
        Ok(Some(Format::Adpcm(adpcm)))
    }

    /// wFormatTag。
    ///
    /// # 契約
    /// - 後: 種類の番号 @test(sake::guests acmstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 決まった番号
    #[flux_rs::spec(fn(&Self) -> u16)]
    pub(super) const fn tag(&self) -> u16 {
        match self {
            Format::Pcm(_) => TAG_PCM,
            Format::Adpcm(adpcm) => adpcm.codec.tag(),
        }
    }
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
    Encode {
        /// 元。
        from: Pcm,
        /// 先。
        to: Adpcm,
    },
}

/// 変換の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Manner {
    /// 揃ったブロックだけを使うか (ACM_STREAMCONVERTF_BLOCKALIGN)。
    pub(super) whole: bool,
    /// Microsoft ADPCM のブロックの頭の選び方。
    pub(super) care: Care,
}

impl Conversion {
    /// 流れの開き方 `care` での、`from` から `to`。
    ///
    /// # 契約
    /// - 拒む: ADPCM どうしか、ADPCM と PCM でチャンネルか周波数が違うか、実時間 ([`Care::Quick`]) で間に合わない形式 ([`Codec::prompt`]) なら `None`
    /// - 後: その組の変換 @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmrates::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Format, &Format, Care) -> Option<Conversion>)]
    pub(super) fn new(from: &Format, to: &Format, care: Care) -> Option<Conversion> {
        let late = |format: &Format| matches!(format, Format::Adpcm(Adpcm { codec, channels, rate, .. }) if !codec.prompt(*channels, *rate));
        if care == Care::Quick && (late(from) || late(to)) {
            return None;
        }
        match (*from, *to) {
            (Format::Pcm(from), Format::Pcm(to)) => Some(Conversion::Pcm { from, to }),
            (Format::Adpcm(from), Format::Pcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Decode { from, to }),
            (Format::Pcm(from), Format::Adpcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Encode { from, to }),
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
            Conversion::Decode { .. } | Conversion::Encode { .. } => true,
        }
    }

    /// 元の `bytes` バイトに要る先のバイト数。
    ///
    /// # 契約
    /// - 拒む: PCM どうしで一フレーム、ADPCM の復号で一ブロックに満たないか、32 ビットを越えれば `None`
    /// - 後: 端数のブロックも一つに数えた大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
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
            Conversion::Encode { from, to } => bytes.div_ceil(to.source_block(*from)?.get()).checked_mul(u32::from(to.align)),
        }
    }

    /// 先の `bytes` バイトを満たす元のバイト数。
    ///
    /// # 契約
    /// - 拒む: 先の一つのまとまり (PCM は一フレーム、ADPCM の復号は一ブロックの標本、圧縮は一ブロック) に満たないか、32 ビットを越えれば `None`
    /// - 後: PCM は切り上げたフレーム、ADPCM は収まる全てのブロックの大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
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
            Conversion::Encode { from, to } => match bytes.checked_div(u32::from(to.align))? {
                0 => None,
                blocks => blocks.checked_mul(to.source_block(*from)?.get()),
            },
        }
    }

    /// `source` を変換する。出力は `room` バイトまで。`whole` なら元の全てのブロックだけを使う (ACM_STREAMCONVERTF_BLOCKALIGN)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: PCM は [`pcm::convert`]。ADPCM の復号は頭から順のブロックの標本で、頭の壊れたブロックがあれば、その前までを書いて 0 バイトと答える。ADPCM への圧縮は [`Adpcm::encode`] @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 変える: strides
    /// - 失敗: 変えうる strides — 圧縮した後で大きさを表せないことがある
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足りないブロックの扱いは形式が決める)
    #[flux_rs::spec(fn(&Self, &[u8], u32, Manner, &mut Strides) -> Option<Converted>)]
    pub(super) fn convert(&self, source: &[u8], room: u32, manner: Manner, strides: &mut Strides) -> Option<Converted> {
        match self {
            Conversion::Pcm { from, to } => pcm::convert(*from, *to, source, room),
            Conversion::Decode { from, to } => from.decode(*to, source, room, manner.whole),
            Conversion::Encode { from, to } => to.encode(*from, source, room, manner, strides),
        }
    }
}

impl Adpcm {
    /// `source` のブロックを復号する。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: IMA は足りない最後のブロックを使ったことにして捨て、Microsoft は頭があれば復号する (一つのチャンネルを 8 ビットへ復号するときは、頭の二つの標本を書かない)。収まらない標本は捨て、16 ビットの IMA は一フレームの単位、他は一つの標本の単位で切る @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足りないブロックの扱いは形式が決める)
    #[flux_rs::spec(fn(&Self, Pcm, &[u8], u32, bool) -> Option<Converted>)]
    fn decode(&self, to: Pcm, source: &[u8], room: u32, whole: bool) -> Option<Converted> {
        let align = usize::from(self.align).max(1);
        let blocks = source.chunks_exact(align);
        let source = if whole { source.strip_suffix(blocks.remainder()).unwrap_or(source) } else { source };
        let used = u32::try_from(source.len()).ok()?;
        let unit = match (self.codec, to.bits) {
            (Codec::Ima, Bits::Sixteen) => to.frame(),
            (Codec::Ms, Bits::Sixteen) => 2,
            (Codec::Ima | Codec::Ms, Bits::Eight) => 1,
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
            // msadp32.acm は、一つのチャンネルを 8 ビットへ復号するときだけ、頭の二つの標本を書かない。
            let skipped = if (self.codec, self.channels, to.bits) == (Codec::Ms, Channels::Mono, Bits::Eight) { 2 } else { 0 };
            for level in samples.into_iter().skip(skipped) {
                pcm::push(&mut bytes, to.bits, level);
            }
        }
        bytes.truncate(limit);
        let wrote = u32::try_from(bytes.len()).ok()?;
        Some(Converted { used, bytes, wrote })
    }
    /// 一ブロックに圧縮する、`from` の元のバイト数。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: ブロックのフレームの数と一フレームのバイト数の積 @test(sake::guests acmpack::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Pcm) -> Option<NonZeroU32>)]
    fn source_block(&self, from: Pcm) -> Option<NonZeroU32> {
        NonZeroU32::new(u32::from(self.samples).checked_mul(from.frame())?)
    }

    /// `source` の標本をブロックに圧縮する。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: IMA は足りない最後のブロックを使ったことにして捨てる。Microsoft は偶数のフレームだけを使い、足りない最後のブロックも、頭の足りないフレームを 0 にして圧縮する (元が一フレームだけなら、使ったことにして捨てる)。収まらないバイトは捨て、二つのチャンネルの IMA は 4 バイトの単位で切る @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 変える: strides
    /// - 失敗: 変えうる strides — 圧縮した後で大きさを表せないことがある
    ///
    /// 篩型で絞らない: 標本はどの数でも (足りないブロックの扱いは形式が決める)
    #[flux_rs::spec(fn(&Self, Pcm, &[u8], u32, Manner, &mut Strides) -> Option<Converted>)]
    fn encode(&self, from: Pcm, source: &[u8], room: u32, manner: Manner, strides: &mut Strides) -> Option<Converted> {
        let block = host_len(self.source_block(from)?.get());
        let pair = host_len(from.frame()).saturating_mul(2);
        let unit = match self.codec {
            Codec::Ima => block,
            Codec::Ms => pair,
        };
        let blocks = if manner.whole { source.strip_suffix(source.chunks_exact(block.max(1)).remainder()).unwrap_or(source) } else { source };
        let ready = blocks.strip_suffix(blocks.chunks_exact(unit.max(1)).remainder()).unwrap_or(blocks);
        let used = if !manner.whole && (ready.is_empty() || self.codec == Codec::Ima) { source.len() } else { ready.len() };
        let mut bytes = Vec::new();
        for frames in ready.chunks(block.max(1)) {
            let mut samples = pcm::heights(from.bits, frames);
            // msadp32.acm は、ブロックの残りが一フレームだけなら、二つ目を 0 として頭を書く。
            samples.resize(samples.len().max(host_len(self.channels.count()).saturating_mul(2)), 0);
            let packed = match self.codec {
                Codec::Ima => adpcm::pack_ima(self.channels, &samples, strides),
                Codec::Ms => adpcm::pack_ms(self.channels, &samples, manner.care),
            };
            bytes.extend(packed.unwrap_or_default());
        }
        let grain = match (self.codec, self.channels) {
            (Codec::Ima, Channels::Stereo) => 4,
            (Codec::Ima, Channels::Mono) | (Codec::Ms, Channels::Mono | Channels::Stereo) => 1,
        };
        bytes.truncate(host_len(room.checked_rem(grain).map_or(0, |over| room.saturating_sub(over))));
        let wrote = u32::try_from(bytes.len()).ok()?;
        Some(Converted { used: u32::try_from(used).ok()?, bytes, wrote })
    }
}
