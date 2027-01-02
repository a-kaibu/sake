//! 行を受け取りながら PNG のファイルを作る。
//!
//! Windows の書き方に合わせて、ファイルは [`PIECE`] バイトの区切りごとに渡す。圧縮した中身は、IDAT の中身がちょうど区切りで
//! 終わる長さだけ集まると一つの IDAT になる (CRC は次の区切りの始め)。

use sake_num::{Clamped, host_len, len64};
use sake_save::Save;

use super::deflate::{Deflate, Effort};
use super::adam7::Interlaced;
use super::{Filtering, Header, Sample, Scan, chunk, filter, palette, row_length};

/// 一度に渡すファイルのバイト数。
const PIECE: usize = 0x1_0000;

/// 作っている途中の PNG のファイル。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Writer {
    sample: Sample,
    effort: Effort,
    filtering: Filtering,
    /// 飛び越す絵の、受け取った行。
    interlaced: Option<Interlaced>,
    /// まだ受け取っていない行の数。
    left: u32,
    /// 直前の行。長さは行のバイト数。
    above: Vec<u8>,
    deflate: Deflate,
    /// 作ったがまだ渡していないファイルのバイト。
    unsent: Vec<u8>,
    /// 渡したバイト数。
    sent: u64,
}

impl Writer {
    /// `header` の絵を書き始める。幅か高さが 0 か、行が長すぎれば `None`。
    ///
    /// # 契約
    /// - 後: IHDR から IDAT の前までのチャンクを持つ @test(sake_image::png_write::tests::windows_files_are_reproduced)
    #[must_use]
    pub fn new(header: &Header<'_>) -> Option<Self> {
        let row = row_length(header.width, header.sample)?;
        let height = header.height;
        if height == 0 {
            return None;
        }
        let (depth, color) = header.sample.codes();
        let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        let mut first = Vec::new();
        first.extend(header.width.to_be_bytes());
        first.extend(height.to_be_bytes());
        first.extend([depth, color, 0, 0, u8::from(header.scan == Scan::Adam7)]);
        chunk(&mut out, *b"IHDR", &first)?;
        chunk(&mut out, *b"sRGB", &[0])?;
        chunk(&mut out, *b"gAMA", &45455_u32.to_be_bytes())?;
        palette(&mut out, header.colors)?;
        if let Some([x, y]) = header.per_metre {
            let mut density = Vec::from(x.to_be_bytes());
            density.extend(y.to_be_bytes());
            density.push(1);
            chunk(&mut out, *b"pHYs", &density)?;
        }
        let interlaced = (header.scan == Scan::Adam7).then(|| Interlaced::new(header.width, height, header.sample));
        let filtered = match &interlaced {
            Some(passes) => passes.window_length()?,
            None => row.checked_add(1)?.checked_mul(host_len(height))?,
        };
        let effort = header.sample.effort(header.filtering);
        let deflate = Deflate::new(filtered, effort);
        Some(Writer { sample: header.sample, effort, filtering: header.filtering, interlaced, left: height, above: vec![0; row], deflate, unsent: out, sent: 0 })
    }

    /// 次の行を足し、書き出せるようになったファイルの区切りを返す。行の途中で切れているか、高さを越えれば `None`。
    ///
    /// # 契約
    /// - 後: 返すのは [`PIECE`] の倍数のバイトで、行の分け方でファイルは変わらない @test(sake_image::png_write::tests::rows_may_arrive_in_any_portions)
    pub fn rows(&mut self, rows: &[u8]) -> Option<Vec<u8>> {
        if !rows.len().is_multiple_of(self.above.len()) {
            return None;
        }
        let count = u32::clamped(rows.len().checked_div(self.above.len())?);
        self.left = self.left.checked_sub(count)?;
        let filtered = self.filtered(rows)?;
        // 流れを閉じるのは finish。閉じて出るバイトは、そこまで書き出さない。
        self.deflate.feed(&filtered, false)?;
        self.packed()?;
        let whole = self.unsent.len().checked_div(PIECE)?.checked_mul(PIECE)?;
        Some(self.send(whole))
    }

    /// 受け取った行 `rows` のうち、圧縮に渡すバイト。飛び越す絵は、全ての行がそろうまで何も渡さない。
    fn filtered(&mut self, rows: &[u8]) -> Option<Vec<u8>> {
        let choice = (self.sample, self.effort, self.filtering);
        let Some(passes) = &mut self.interlaced else { return Some(filter::rows(rows, &mut self.above, choice)) };
        passes.hold(rows);
        if self.left == 0 { passes.filtered(choice) } else { Some(Vec::new()) }
    }

    /// 残りのバイトを返して終える。行が足りなければ `None`。
    ///
    /// # 契約
    /// - 後: これまでの区切りと合わせて一つのファイル @test(sake_image::png_write::tests::rows_may_arrive_in_any_portions)
    #[must_use]
    pub fn finish(mut self) -> Option<Vec<u8>> {
        if self.left != 0 {
            return None;
        }
        self.deflate.feed(&[], true)?;
        self.packed()?;
        let rest = core::mem::take(self.deflate.output());
        if !rest.is_empty() {
            chunk(&mut self.unsent, *b"IDAT", &rest)?;
        }
        chunk(&mut self.unsent, *b"IEND", &[])?;
        Some(self.unsent)
    }

    /// 区切りまで集まった圧縮した中身を IDAT にする。
    fn packed(&mut self) -> Option<()> {
        loop {
            // 長さと型の後から、次の区切りまで。
            let used = self.sent.saturating_add(len64(self.unsent.len())).saturating_add(8).checked_rem(len64(PIECE))?;
            let room = PIECE.checked_sub(usize::try_from(used).ok()?)?;
            let compressed = self.deflate.output();
            if compressed.len() < room {
                return Some(());
            }
            let part: Vec<u8> = compressed.drain(..room).collect();
            chunk(&mut self.unsent, *b"IDAT", &part)?;
        }
    }

    fn send(&mut self, length: usize) -> Vec<u8> {
        let rest = self.unsent.split_off(length.min(self.unsent.len()));
        self.sent = self.sent.saturating_add(len64(length));
        core::mem::replace(&mut self.unsent, rest)
    }
}
