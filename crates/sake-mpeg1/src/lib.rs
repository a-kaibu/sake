//! MPEG-1 (ISO/IEC 11172) の復号: システムストリーム・映像・音 (層 II)。
//!
//! 画素と音の標本は、Windows の復号器 (quartz の MPEG Video Decoder と MPEG Audio Decoder) の出力とビットまで同じ
//! (docs/measured/mpeg1.md)。

#[cfg(flux)]
extern crate flux_core;

mod audio;
mod bits;
mod block;
mod codes;
mod frame;
mod motion;
mod system;
mod video;

pub use self::audio::{Audio, Channels, FRAME_SAMPLES, Header, sound_end};
pub use self::block::ZIGZAG;
pub use self::frame::{Frame, Size, Start};
pub use self::system::{Declared, Elementary, Payload, Splitter, Streams, Ticks};
pub use self::video::{Picture, Rate, Sequence, Video, last_shown};

/// 復号できないストリームの理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// 符号の途中で終わる。
    Cut,
    /// どの符号でもないビットの並び。
    Code,
    /// ヘッダの値が仕様の外。
    Header,
    /// 絵・スライス・マクロブロックの並びが仕様の外。
    Order,
}
