//! ドライバの作法ごとの提案。

use sake_msacm32_core::host::{GSM_SAMPLES, gsm_fields, law_fields};
use sake_num::{Absent, OrAbsent as _};
use super::super::driver::{NOTPOSSIBLE, NOTSUPPORTED};
use sake_msacm32_core::format::{Adpcm, Codec, Fields, Format, TAG_ALAW, TAG_MPEG, TAG_ULAW, bits, channels};
use sake_msacm32_core::pcm::{Bits, Pcm};
use super::*;

/// 勧め方 `style` の駆動部が、元の形式 `source` と求め `wish` に勧める形式のバイト。`wish` の種類はその駆動部の扱うもの。
///
/// # 契約
/// - 拒む: 決まりの無い旗は msadp32.acm の他は MMSYSERR_NOTSUPPORTED。扱わない元の形式か、求めに合う変換が無ければ ACMERR_NOTPOSSIBLE
/// - 後: PCM の変換はどの周波数 (0 も) でも求めのとおりの PCM、圧縮はチャンネルと周波数を元と同じにした標準の形式、伸張は元と同じチャンネルと周波数の 16 ビットか求めの 8 ビットの PCM @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn offer(style: Style, source: &Format, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    if wish.other && style != Style::Adpcm(Codec::Ms) {
        return Err(Refusal::new(NOTSUPPORTED));
    }
    match (style, source) {
        (Style::Converter, Format::Pcm(pcm)) => converted(*pcm, wish),
        (Style::Adpcm(codec), Format::Pcm(pcm)) => packed(codec, *pcm, wish),
        (Style::Adpcm(codec), Format::Adpcm(adpcm)) if adpcm.fields().tag == codec.tag() => unpacked(codec, adpcm, wish),
        (Style::Law, Format::Pcm(pcm)) => law(*pcm, wish),
        (Style::Gsm, Format::Pcm(pcm)) => gsm(*pcm, wish),
        (Style::Mpeg, Format::Pcm(_)) => Err(mpeg(wish)),
        (Style::Adpcm(_) | Style::Converter | Style::Law | Style::Gsm | Style::Mpeg, Format::Adpcm(_)) => Err(Refusal::new(NOTPOSSIBLE)),
    }
}

/// PCM の変換の勧め。
///
/// # 契約
/// - 拒む: PCM でない形式か、1・2 でないチャンネルか、8・16 でないビット数を求めれば [`compare`] の答え
/// - 後: 決めていない欄は元と同じ @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn converted(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let count = wish.channels.and_then(channels).absent(Absent::Omitted, pcm.channels);
    let depth = wish.bits.and_then(bits).absent(Absent::Omitted, pcm.bits);
    let shape = Fields::pcm(count, wish.rate.absent(Absent::Omitted, pcm.rate.get()), depth);
    compare(wish, &shape).map(|()| shape.bytes())
}

/// 二つの ADPCM の圧縮の勧め。
///
/// # 契約
/// - 拒む: 求めに合わなければ、imaadp32.acm は [`compare`] の答え、msadp32.acm は何も書かずに ACMERR_NOTPOSSIBLE
/// - 後: チャンネルと周波数が元と同じ標準の形式 @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn packed(codec: Codec, pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(adpcm) = Adpcm::standard(codec, pcm.channels, pcm.rate) else { return Err(Refusal::new(NOTPOSSIBLE)) };
    match (compare(wish, &adpcm.fields()), codec) {
        (Ok(()), Codec::Ima | Codec::Ms) => Ok(adpcm.bytes()),
        (Err(refusal), Codec::Ima) => Err(refusal),
        (Err(_), Codec::Ms) => Err(Refusal::new(NOTPOSSIBLE)),
    }
}

/// 二つの ADPCM の伸張の勧め。
///
/// # 契約
/// - 拒む: 求めに合わなければ [`compare`] の答え。msadp32.acm は、チャンネルか周波数が違えば何も書かない
/// - 後: 元と同じチャンネルと周波数の、16 ビットか求めの 8 ビットの PCM @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn unpacked(codec: Codec, adpcm: &Adpcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let shape = Fields::pcm(adpcm.channels(), adpcm.fields().rate, wish.bits.and_then(bits).absent(Absent::Omitted, Bits::Sixteen));
    let moved = !Wish { bits: None, ..*wish }.fits(&shape);
    if codec == Codec::Ms && moved {
        return Err(Refusal::new(NOTPOSSIBLE));
    }
    compare(wish, &shape).map(|()| shape.bytes())
}

/// 復号だけの MPEG Layer-3 の答え。
///
/// # 契約
/// - 後: ACMERR_NOTPOSSIBLE で、種類が合えば、決めていない種類と、決めていない (0 の) ビット数を書く @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn mpeg(wish: &Wish) -> Refusal {
    let mut refusal = Refusal::new(NOTPOSSIBLE);
    if wish.tag.is_none_or(|tag| tag == TAG_MPEG) {
        refusal.filled = Filled { tag: wish.tag.is_none().then_some(TAG_MPEG), bits: wish.bits.is_none().then_some(0), channels: None, rate: None };
    }
    refusal
}

/// G.711 の勧め。種類を決めなければ A-law。
///
/// # 契約
/// - 拒む: 16 ビットでない元なら何も書かずに ACMERR_NOTPOSSIBLE、求めに合わなければ [`compare`] の答え
/// - 後: 一つの標本が一バイトの WAVEFORMATEX で、cbSize は 0 @kani(acm_law_shapes) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn law(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    if pcm.bits != Bits::Sixteen {
        return Err(Refusal::new(NOTPOSSIBLE));
    }
    let tag = if wish.tag == Some(TAG_ULAW) { TAG_ULAW } else { TAG_ALAW };
    let shape = law_fields(tag, pcm);
    compare(wish, &shape).map(|()| {
        let mut bytes = shape.bytes();
        bytes.extend(0u16.to_le_bytes());
        bytes
    })
}

/// GSM 6.10 の勧め。
///
/// # 契約
/// - 拒む: 二つのチャンネルなら何も書かずに ACMERR_NOTPOSSIBLE、求めに合わなければ [`compare`] の答え
/// - 後: 65 バイトに 320 フレームの GSM610WAVEFORMAT @kani(acm_law_shapes) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn gsm(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(shape) = gsm_fields(pcm) else { return Err(Refusal::new(NOTPOSSIBLE)) };
    compare(wish, &shape).map(|()| {
        let mut bytes = shape.bytes();
        for word in [2, GSM_SAMPLES] {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    })
}
