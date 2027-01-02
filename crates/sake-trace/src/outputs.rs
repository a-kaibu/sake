//! 論理出力 (画面・音・HTML の部品) の記録の形。
//!
//! 画面と音と HTML の部品はゲストへ何も返さないが、記録は順序・時刻・大きさと、画素や PCM や文書の SHA-256 を持つ。
//! 再生はそれを実行が出した出力と比べ、最初に食い違った出力の位置を [`super::Divergence`] として返す。

use kome::{Duration, Instant};
use sake_num::Clamped;
use sha2::{Digest, Sha256};

use sake::host::{Border, Frame, Shown, Page, PagePlace, PageView, Sound, SoundFormat, SoundSpeed, SoundStream};

/// 見せた画面の記録の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameKey {
    /// ウィンドウのハンドル。
    pub window: u32,
    /// 画面の座標のクライアントの左上。
    pub left: i32,
    /// 画面の座標のクライアントの左上。
    pub top: i32,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 見せた時刻。
    pub at: Instant,
    /// 画素のバイト数。
    pub len: u64,
    /// 画素の SHA-256。
    pub pixels: [u8; 32],
}

impl FrameKey {
    /// `frame` の記録の形。
    ///
    /// # 契約
    /// - 後: 画面の位置・大きさ・時刻と、画素のバイト数と SHA-256。領域のある画面か透ける画面の SHA-256 は、画素と領域の長方形と不透明さを合わせたもの @test(a_changed_frame_or_sound_is_found)
    #[must_use]
    pub fn of(frame: &Frame) -> FrameKey {
        let mut key = FrameKey::keyed(frame.window, (frame.left, frame.top), (frame.width, frame.height), frame.at, &frame.shown);
        if frame.shape.is_some() || frame.alpha != u8::MAX {
            let mut seen = frame.shown.pixels().into_owned();
            seen.extend(frame.shape.iter().flatten().flat_map(|part| [part.left, part.top, part.right, part.bottom]).flat_map(i32::to_le_bytes));
            seen.extend((frame.alpha != u8::MAX).then_some(frame.alpha));
            key.pixels = digest(&seen);
        }
        key
    }
}

impl FrameKey {
    /// 枠 `border` の記録の形 (位置と大きさはウィンドウのもの)。
    ///
    /// # 契約
    /// - 後: 枠の位置・大きさ・時刻と、画素のバイト数と SHA-256 @test(a_changed_frame_or_sound_is_found)
    #[must_use]
    pub fn of_border(border: &Border) -> FrameKey {
        FrameKey::keyed(border.window, (border.left, border.top), (border.width, border.height), border.at, &border.shown)
    }

    /// 画面と枠の記録の形を作る。
    fn keyed(window: u32, (left, top): (i32, i32), (width, height): (u32, u32), at: Instant, shown: &Shown) -> FrameKey {
        let pixels = shown.pixels();
        FrameKey { window, left, top, width, height, at, len: len(&pixels), pixels: digest(&pixels) }
    }
}

/// 鳴らした音の記録の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundKey {
    /// 流れを開いた。
    Open {
        /// 流れ。
        stream: SoundStream,
        /// 形式。
        format: SoundFormat,
    },
    /// サンプルを鳴らした。
    Play {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし終えた時刻。
        at: Instant,
        /// PCM のバイト数。
        len: u64,
        /// PCM の SHA-256。
        pcm: [u8; 32],
    },
    /// MIDI の音楽を鳴らし始めた。
    Music {
        /// 流れ。
        stream: SoundStream,
        /// 鳴らし始めた時刻。
        at: Instant,
        /// 鳴らし始める所 (音楽の時刻)。
        from: Duration,
        /// ファイルのバイト数。
        len: u64,
        /// ファイルの SHA-256。
        file: [u8; 32],
    },
    /// MIDI のメッセージを送った。
    Midi {
        /// 流れ。
        stream: SoundStream,
        /// 送った時刻。
        at: Instant,
        /// バイト数。
        len: u64,
        /// メッセージの SHA-256。
        message: [u8; 32],
    },
    /// 流れの音の大きさを変えた。
    Gain {
        /// 流れ。
        stream: SoundStream,
        /// 左の大きさ。
        left: u16,
        /// 右の大きさ。
        right: u16,
    },
    /// 流れを鳴らす速さを変えた。
    Speed {
        /// 流れ。
        stream: SoundStream,
        /// 速さ。
        speed: SoundSpeed,
    },
    /// 流れを閉じた。
    Close {
        /// 流れ。
        stream: SoundStream,
    },
    /// 音の大きさを変えた。
    Volume {
        /// 左の大きさ。
        left: u16,
        /// 右の大きさ。
        right: u16,
    },
    /// 終端の音量の倍率を変えた。
    Loudness {
        /// 左の倍率 (f32 のビット)。
        left: u32,
        /// 右の倍率 (f32 のビット)。
        right: u32,
    },
}

impl SoundKey {
    /// `sound` の記録の形。
    ///
    /// # 契約
    /// - 後: 開く・速さ・閉じる・大きさはそのまま、鳴らした音は流れ・時刻と PCM のバイト数と SHA-256、音楽は流れ・時刻・始める所とファイルのバイト数と SHA-256 @test(a_changed_frame_or_sound_is_found)
    #[must_use]
    pub fn of(sound: &Sound) -> SoundKey {
        match sound {
            Sound::Open { stream, format } => SoundKey::Open { stream: *stream, format: *format },
            Sound::Play { stream, at, bytes } => SoundKey::Play { stream: *stream, at: *at, len: len(bytes), pcm: digest(bytes) },
            Sound::Music { stream, at, from, file } => SoundKey::Music { stream: *stream, at: *at, from: *from, len: len(file), file: digest(file) },
            Sound::Midi { stream, at, bytes } => SoundKey::Midi { stream: *stream, at: *at, len: len(bytes), message: digest(bytes) },
            Sound::Gain { stream, left, right } => SoundKey::Gain { stream: *stream, left: *left, right: *right },
            Sound::Speed { stream, speed } => SoundKey::Speed { stream: *stream, speed: *speed },
            Sound::Close { stream } => SoundKey::Close { stream: *stream },
            Sound::Volume { left, right } => SoundKey::Volume { left: *left, right: *right },
            Sound::Loudness { left, right } => SoundKey::Loudness { left: *left, right: *right },
        }
    }
}

/// HTML の部品の変化の記録の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageKey {
    /// 部品を開いた。
    Open {
        /// 部品。
        view: PageView,
        /// 場所。
        place: PagePlace,
    },
    /// 部品の場所か、見えるかが変わった。
    Place {
        /// 部品。
        view: PageView,
        /// 新しい場所。
        place: PagePlace,
    },
    /// 部品の文書を替えた。
    Load {
        /// 部品。
        view: PageView,
        /// 替えた時刻。
        at: Instant,
        /// 文書のバイト数。
        len: u64,
        /// 文書の SHA-256。
        html: [u8; 32],
    },
    /// 部品を閉じた。
    Close {
        /// 部品。
        view: PageView,
    },
}

impl PageKey {
    /// `page` の記録の形。
    ///
    /// # 契約
    /// - 後: 開く・動かす・閉じるはそのまま、替えた文書は部品・時刻と文書のバイト数と SHA-256 @test(a_changed_page_is_found)
    #[must_use]
    pub fn of(page: &Page) -> PageKey {
        match page {
            Page::Open { view, place } => PageKey::Open { view: *view, place: *place },
            Page::Place { view, place } => PageKey::Place { view: *view, place: *place },
            Page::Load { view, at, html } => PageKey::Load { view: *view, at: *at, len: len(html), html: digest(html) },
            Page::Close { view } => PageKey::Close { view: *view },
        }
    }
}

/// バイト数 (u64 に収まらなければ u64::MAX)。
fn len(bytes: &[u8]) -> u64 {
    u64::clamped(bytes.len())
}

/// `bytes` の SHA-256。
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
