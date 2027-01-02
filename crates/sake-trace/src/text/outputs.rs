//! 論理出力 (画面・音・HTML の部品) の行。
//!
//! | やり取り | 形 |
//! | --- | --- |
//! | frame | `frame <ウィンドウ> <左> <上> <幅> <高さ> <時刻> <画素のバイト数> <画素の SHA-256>` |
//! | sound | `sound open <流れ> <周波数> <チャンネル数> <8・16・float32>`、`sound play <流れ> <時刻> <PCM のバイト数> <PCM の SHA-256>`、`sound music <流れ> <時刻> <始める所> <ファイルのバイト数> <ファイルの SHA-256>`、`sound midi <流れ> <時刻> <バイト数> <SHA-256>`、`sound gain <流れ> <左> <右>`、`sound speed <流れ> <単精度の速さのビット>`、`sound close <流れ>`、`sound volume <左> <右>` |
//! | page | `page open <部品> <左> <上> <幅> <高さ> <shown か hidden>`、`page place ...` (同じ形)、`page load <部品> <時刻> <文書のバイト数> <文書の SHA-256>`、`page close <部品>` |

use kome::Duration;

use super::{Words, hex};
use sake::host::{PagePlace, PageView, SoundFormat, SoundSample, SoundSpeed, SoundStream};
use crate::{FrameKey, PageKey, ReplayError, SoundKey};

/// 画面の行 (`frame` の後ろ)。
///
/// # 契約
/// - 後: 画面の位置・大きさ・時刻・画素のバイト数・SHA-256 を空白で区切った語の列。`read_frame` で読むと同じ形に戻る @test(any_text_is_read_or_refused)
pub(super) fn frame(key: &FrameKey) -> String {
    format!("frame {}", words(key))
}

/// 枠の行。
///
/// # 契約
/// - 後: `border` の後ろに画面の行と同じ語の列。`read_frame` で読むと同じ形に戻る @test(any_text_is_read_or_refused)
pub(super) fn border(key: &FrameKey) -> String {
    format!("border {}", words(key))
}

/// 画面か枠の記録の形の語の列。
fn words(key: &FrameKey) -> String {
    format!("{} {} {} {} {} {} {} {}", key.window, key.left, key.top, key.width, key.height, key.at.nanos(), key.len, hex(&key.pixels))
}

/// 音の行 (`sound` の後ろ)。
///
/// # 契約
/// - 後: 音の種類 (open, play, music, midi, gain, speed, close, volume) と中身を空白で区切った語の列。`read_sound` で読むと同じ形に戻る @test(any_text_is_read_or_refused)
pub(super) fn sound(key: &SoundKey) -> String {
    match key {
        SoundKey::Open { stream, format } => format!("sound open {} {} {} {}", stream.0, format.rate, format.channels, sample_word(format.sample)),
        SoundKey::Play { stream, at, len, pcm } => format!("sound play {} {} {len} {}", stream.0, at.nanos(), hex(pcm)),
        SoundKey::Music { stream, at, from, len, file } => format!("sound music {} {} {} {len} {}", stream.0, at.nanos(), from.nanos(), hex(file)),
        SoundKey::Midi { stream, at, len, message } => format!("sound midi {} {} {len} {}", stream.0, at.nanos(), hex(message)),
        SoundKey::Gain { stream, left, right } => format!("sound gain {} {left} {right}", stream.0),
        SoundKey::Speed { stream, speed } => format!("sound speed {} {}", stream.0, speed.ratio().to_bits()),
        SoundKey::Close { stream } => format!("sound close {}", stream.0),
        SoundKey::Volume { left, right } => format!("sound volume {left} {right}"),
        SoundKey::Loudness { left, right } => format!("sound loudness {left} {right}"),
    }
}

/// 部品の場所の語。
///
/// # 契約
/// - 後: 左・上・幅・高さと、見えるかの語 (shown か hidden) を空白で区切った列 @test(any_text_is_read_or_refused)
fn place_words(place: &PagePlace) -> String {
    let shown = if place.shown { "shown" } else { "hidden" };
    format!("{} {} {} {} {shown}", place.left, place.top, place.width, place.height)
}

/// HTML の部品の行 (`page` の後ろ)。
///
/// # 契約
/// - 後: 変化の種類 (open, place, load, close) と中身を空白で区切った語の列。`read_page` で読むと同じ形に戻る @test(any_text_is_read_or_refused)
pub(super) fn page(key: &PageKey) -> String {
    match key {
        PageKey::Open { view, place } => format!("page open {} {}", view.0, place_words(place)),
        PageKey::Place { view, place } => format!("page place {} {}", view.0, place_words(place)),
        PageKey::Load { view, at, len, html } => format!("page load {} {} {len} {}", view.0, at.nanos(), hex(html)),
        PageKey::Close { view } => format!("page close {}", view.0),
    }
}

/// 一サンプルの表し方の語。
///
/// # 契約
/// - 後: 整数はビット数、浮動小数点は float32 @test(sake::trace sound_formats_and_speeds_are_read_back)
const fn sample_word(sample: SoundSample) -> &'static str {
    match sample {
        SoundSample::Unsigned8 => "8",
        SoundSample::Signed16 => "16",
        SoundSample::Float32 => "float32",
    }
}

impl Words<'_> {
    /// 次の語を一サンプルの表し方として読んで返す。
    fn sample(&mut self) -> Result<SoundSample, ReplayError> {
        match self.word()? {
            "8" => Ok(SoundSample::Unsigned8),
            "16" => Ok(SoundSample::Signed16),
            "float32" => Ok(SoundSample::Float32),
            _ => Err(self.bad("8 か 16 か float32")),
        }
    }

    /// 次の語を SHA-256 として読んで返す。
    #[flux_rs::spec(fn(&mut Self) -> Result<[u8; 32], ReplayError>)]
    fn digest(&mut self) -> Result<[u8; 32], ReplayError> {
        let bytes = self.hex()?;
        <[u8; 32]>::try_from(bytes).map_err(|_| self.bad("SHA-256 の形でない"))
    }

    /// 次の語を数として読んで返す。
    #[flux_rs::spec(fn(&mut Self) -> Result<u16, ReplayError>)]
    fn u16(&mut self) -> Result<u16, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("16 ビットの数でない"))
    }
}

/// `frame` の後ろの語を読む。
///
/// # 契約
/// - 拒む: 数か SHA-256 の読めない語は誤り @test(the_text_format_is_refused_line_by_line)
/// - 後: `frame` の書いた語の列を読んだ画面の形 @test(any_text_is_read_or_refused)
/// - 失敗: 変えうる words — 誤りの語までを読み進めたまま
pub(super) fn read_frame(words: &mut Words<'_>) -> Result<FrameKey, ReplayError> {
    Ok(FrameKey { window: words.u32()?, left: words.i32()?, top: words.i32()?, width: words.u32()?, height: words.u32()?, at: words.instant()?, len: words.u64()?, pixels: words.digest()? })
}

/// `sound` の後ろの語を読む。
///
/// # 契約
/// - 拒む: 知らない音の種類、数か SHA-256 の読めない語は誤り @test(the_text_format_is_refused_line_by_line)
/// - 後: `sound` の書いた語の列を読んだ音の形 @test(any_text_is_read_or_refused)
/// - 失敗: 変えうる words — 誤りの語までを読み進めたまま
pub(super) fn read_sound(words: &mut Words<'_>) -> Result<SoundKey, ReplayError> {
    match words.word()? {
        "open" => {
            let stream = SoundStream(words.u32()?);
            Ok(SoundKey::Open { stream, format: SoundFormat { rate: words.u32()?, channels: words.u16()?, sample: words.sample()? } })
        }
        "play" => Ok(SoundKey::Play { stream: SoundStream(words.u32()?), at: words.instant()?, len: words.u64()?, pcm: words.digest()? }),
        "music" => Ok(SoundKey::Music { stream: SoundStream(words.u32()?), at: words.instant()?, from: Duration::from_nanos(words.u64()?), len: words.u64()?, file: words.digest()? }),
        "midi" => Ok(SoundKey::Midi { stream: SoundStream(words.u32()?), at: words.instant()?, len: words.u64()?, message: words.digest()? }),
        "gain" => Ok(SoundKey::Gain { stream: SoundStream(words.u32()?), left: words.u16()?, right: words.u16()? }),
        "speed" => {
            let stream = SoundStream(words.u32()?);
            let speed = SoundSpeed::new(f32::from_bits(words.u32()?)).ok_or(words.bad("有限の正の数でない速さ"))?;
            Ok(SoundKey::Speed { stream, speed })
        }
        "close" => Ok(SoundKey::Close { stream: SoundStream(words.u32()?) }),
        "volume" => Ok(SoundKey::Volume { left: words.u16()?, right: words.u16()? }),
        "loudness" => Ok(SoundKey::Loudness { left: words.u32()?, right: words.u32()? }),
        _ => Err(words.bad("open か play か music か midi か gain か speed か close か volume か loudness")),
    }
}

/// 部品の場所の語を読む。
///
/// # 契約
/// - 拒む: 数の読めない語か、shown でも hidden でもない語は誤り @test(the_text_format_is_refused_line_by_line)
/// - 後: `place_words` の書いた語の列を読んだ場所 @test(any_text_is_read_or_refused)
/// - 失敗: 変えうる words — 誤りの語までを読み進めたまま
fn read_place(words: &mut Words<'_>) -> Result<PagePlace, ReplayError> {
    let (left, top, width, height) = (words.i32()?, words.i32()?, words.u32()?, words.u32()?);
    let shown = match words.word()? {
        "shown" => true,
        "hidden" => false,
        _ => return Err(words.bad("shown か hidden")),
    };
    Ok(PagePlace { left, top, width, height, shown })
}

/// `page` の後ろの語を読む。
///
/// # 契約
/// - 拒む: 知らない変化の種類、数か場所か SHA-256 の読めない語は誤り @test(the_text_format_is_refused_line_by_line)
/// - 後: `page` の書いた語の列を読んだ変化の形 @test(any_text_is_read_or_refused)
/// - 失敗: 変えうる words — 誤りの語までを読み進めたまま
pub(super) fn read_page(words: &mut Words<'_>) -> Result<PageKey, ReplayError> {
    match words.word()? {
        "open" => Ok(PageKey::Open { view: PageView(words.u32()?), place: read_place(words)? }),
        "place" => Ok(PageKey::Place { view: PageView(words.u32()?), place: read_place(words)? }),
        "load" => Ok(PageKey::Load { view: PageView(words.u32()?), at: words.instant()?, len: words.u64()?, html: words.digest()? }),
        "close" => Ok(PageKey::Close { view: PageView(words.u32()?) }),
        _ => Err(words.bad("open か place か load か close")),
    }
}
