//! 見出しを読んだ結果。

use super::*;
use super::bitmap::Bitmap;
use super::jpeg::Jpeg;

/// 流れから読み終えた見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// Stat の答えた流れの大きさ。
    pub size: u64,
    /// 最初の IDAT より前の塊。PLTE の中身は索引の色のときだけ入る。
    pub chunks: Vec<Chunk>,
    /// 最初の IDAT の塊の見出し。
    pub pixels: [u8; 8],
    /// 最初の IDAT の塊の位置。
    pub at: u64,
}

impl Opened {
    /// 読んだ塊を並べた、画素の塊の見出しで終わる PNG。絵の見え方を決める塊が途中までしか読めていなければ、答えは測っていないので
    /// `None`。
    ///
    /// # 契約
    /// - 拒む: 中身が長さに満たない PLTE (索引の色)・tRNS・pHYs は `None` @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    /// - 後: シグネチャ、各塊の長さと名前と中身と CRC (足りない分は 0)、画素の塊の長さと名前 @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    #[must_use]
    pub fn file(&self) -> Option<Vec<u8>> {
        let mut file = SIGNATURE.to_vec();
        for chunk in &self.chunks {
            let [a, b, c, d, e, f, g, h] = chunk.header;
            let kind = [e, f, g, h];
            let data = usize::try_from(u32::from_be_bytes([a, b, c, d])).ok()?;
            // 索引でない色の PLTE は読まないので、並べない。
            if kind == *b"PLTE" && chunk.body.is_empty() {
                continue;
            }
            if matches!(&kind, b"PLTE" | b"tRNS" | b"pHYs") && chunk.body.len() < data {
                return None;
            }
            let whole = data.checked_add(4)?;
            file.extend_from_slice(&chunk.header);
            file.extend(chunk.body.iter().take(whole));
            file.resize(file.len().checked_add(whole.saturating_sub(chunk.body.len()))?, 0);
        }
        file.extend_from_slice(&self.pixels);
        Some(file)
    }
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 読み終えた。
    Opened(Opened),
    /// BMP の見出しを読み終えた。
    Bitmap(Bitmap),
    /// JPEG の見出しを読み終えた。
    Jpeg(Jpeg),
    /// GIF を最初の絵まで読み終えた。
    Gif {
        /// 呼ばれたときの流れの位置。
        base: u64,
        /// 読み終えた最初の絵。
        found: gif::Found,
    },
    /// OnLoad の GIF を終わりまで読み終えた。
    Animated {
        /// 呼ばれたときの流れの位置。
        base: u64,
        /// 読み終えた絵。
        loaded: Box<gif::Loaded>,
    },
    /// この HRESULT で断る。流れの位置はもう扱わない。
    Refused(u32),
    /// 流れが知らないインターフェイスに答えた。Windows は表の先の方法を呼んで落ちる。
    Accepted,
    /// ほかの形式か短すぎる名乗り。Windows の呼び順は、この形では測っていない。
    Unmeasured,
}
