//! ゲームの作った流れ (IStream) の PNG から WICDecodeMetadataCacheOnDemand のデコーダーを作るまでの、流れの呼び順。
//!
//! ゲームの流れは呼ばれた順と中身を見られるので、Windows と同じ順に同じ大きさで呼ぶ。流れを呼ぶのは実行の側で、ここは答えから
//! 次の呼び出しを決めるだけである。規則は Windows 実機 (CI の windows-2025) で測った (docs/measured/windowscodecs.md の
//! 「ゲストの作った流れの PNG」)。

pub mod bitmap;
pub mod copying;
pub mod creating;
pub mod exif;
pub mod gif;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod measured;
pub mod jpeg;
pub mod lines;
pub mod markers;
pub mod metadata;
pub mod onload;
pub mod photoshop;
pub mod pixels;
pub mod scan;
pub mod sniffing;
#[cfg(test)]
mod tests;
pub(crate) mod asking;
mod calls;
mod opening;
mod outcome;

pub use calls::{Answer, Ask, Chunk};
pub use opening::Opening;
use sake_image::xmp;
use opening::Stage;
pub use outcome::{Next, Opened};

/// 流れから読めない形式 (WINCODEC_ERR_UNKNOWNIMAGEFORMAT)。見出しの読みの失敗もこれになる。
pub const UNKNOWN_FORMAT: u32 = 0x8898_2f07;

/// 読み手が見つからない (WINCODEC_ERR_COMPONENTNOTFOUND)。
pub const NO_COMPONENT: u32 = 0x8898_2f50;

/// PNG のシグネチャ。
const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
