//! WAVEFORMATEX の決まり の証明。Windows 実機との照合は guest/acmstream.c の縦断試験。

use std::num::NonZeroU32;

use super::{Adpcm, Codec, bits, channels};
use crate::win::msacm32::pcm::{Channels, Pcm};

/// 一フレームのバイト数はチャンネルの数とビット数の積で、WAVEFORMATEX の数からは 1・2 チャンネルと 8・16 ビットだけを受け取る。
#[kani::proof]
#[kani::unwind(1)]
fn acm_pcm_shapes() {
    let (count, depth): (u16, u16) = (kani::any(), kani::any());
    let channels = channels(count);
    let bits = bits(depth);
    assert_eq!(channels.is_some(), count == 1 || count == 2);
    assert_eq!(bits.is_some(), depth == 8 || depth == 16);
    if let (Some(channels), Some(bits)) = (channels, bits) {
        assert_eq!((channels.count(), channels.number()), (u32::from(count), count));
        assert_eq!(Pcm { channels, rate: NonZeroU32::MIN, bits }.frame(), u32::from(count) * u32::from(depth) / 8);
    }
}

/// ブロックのフレームの数は、頭の標本と差分の数の和。差分が無いか割り切れないブロックは拒む。勧めるブロックはどの周波数でも標準の形になる。
#[kani::proof]
#[kani::unwind(1)]
fn acm_adpcm_blocks() {
    let codec = if kani::any() { Codec::Ima } else { Codec::Ms };
    let channels = if kani::any() { Channels::Mono } else { Channels::Stereo };
    let align: u16 = kani::any();
    let (head, kept, unit) = match codec {
        Codec::Ima => (4, 1, 4 * channels.count()),
        Codec::Ms => (7, 2, 1),
    };
    assert_eq!(codec.head(), (head, kept));
    assert_eq!(codec.tag(), if codec == Codec::Ima { 0x11 } else { 2 });
    let (bytes, start) = (u32::from(align), head * channels.count());
    let expected = (bytes > start && (bytes - start) % unit == 0).then(|| (bytes - start) * 2 / channels.count() + kept);
    assert_eq!(codec.samples(channels, align), expected);
    let rate: u32 = kani::any();
    let Some(rate) = NonZeroU32::new(rate) else { return };
    let block = Adpcm::suggested(channels, rate);
    let one = if rate.get() <= 11025 { 256 } else if rate.get() <= 22050 { 512 } else { 1024 };
    assert_eq!(u32::from(block), one * channels.count());
    assert!(codec.samples(channels, block).is_some());
}

/// IMA は一秒の標本が 88200 までの形式だけを実時間で受け取り、Microsoft はどの周波数でも受け取る。
#[kani::proof]
#[kani::unwind(3)]
fn acm_adpcm_prompt() {
    let rate: u32 = kani::any();
    let Some(rate) = NonZeroU32::new(rate) else { return };
    let samples = |channels: Channels| u64::from(rate.get()) * u64::from(channels.count());
    for channels in [Channels::Mono, Channels::Stereo] {
        assert_eq!(Codec::Ima.prompt(channels, rate), samples(channels) <= 88200);
        assert!(Codec::Ms.prompt(channels, rate));
    }
}
