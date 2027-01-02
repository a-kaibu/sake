//! 行を受け取りながら書き出す。libjpeg と同じに、MCU の段がそろうたびに符号にし、ファイルは 64KiB の区切りごとに渡す。

use sake_num::{Clamped, host_len};
use sake_save::Save;

use super::entropy::{Entropy, Tables};
use super::plane::{At, components};
use super::tables::Quantizer;
use super::{Header, Pixels, prelude};

/// ファイルを渡す区切り。
const PIECE: usize = 0x1_0000;

/// 書き出している JPEG。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Writer {
    header: Header,
    /// まだ受け取っていない行の数。
    left: u32,
    /// MCU の段に足りない行。
    pending: Vec<u8>,
    entropy: Entropy,
    /// 作ったがまだ渡していないファイルのバイト。
    unsent: Vec<u8>,
}

impl Writer {
    /// `header` の絵を書き始める。幅か高さが 0 か 65535 を越えれば `None`。
    ///
    /// # 契約
    /// - 後: 走査の見出しまでを持つ @test(sake_image::jpeg_write::tests::windows_files_are_reproduced)
    #[must_use]
    pub fn new(header: &Header) -> Option<Self> {
        if [header.width, header.height].iter().any(|&side| side == 0 || side > u32::from(u16::MAX)) {
            return None;
        }
        let parts = match header.pixels {
            Pixels::Gray => 1,
            Pixels::Bgr => 3,
        };
        let unsent = prelude(header, &components(&Header { width: 1, height: 1, ..*header }, &vec![0; host_len(header.pixels.bytes())]))?;
        Some(Writer { header: *header, left: header.height, pending: Vec::new(), entropy: Entropy::new(parts), unsent })
    }

    /// 次の行を足し、書き出せるようになったファイルの区切りを返す。行の途中で切れているか、高さを越えれば `None`。
    ///
    /// # 契約
    /// - 後: 返すのは 64KiB の倍数のバイトで、行の分け方でファイルは変わらない @test(sake_image::jpeg_write::tests::pieces_leave_when_windows_writes_them)
    pub fn rows(&mut self, rows: &[u8]) -> Option<Vec<u8>> {
        let row = host_len(self.header.width.checked_mul(self.header.pixels.bytes())?);
        if !rows.len().is_multiple_of(row) {
            return None;
        }
        self.left = self.left.checked_sub(u32::clamped(rows.len().checked_div(row)?))?;
        self.pending.extend_from_slice(rows);
        // 色の MCU は 16 行、灰色は 8 行。
        let side: usize = if self.header.pixels == Pixels::Bgr { 16 } else { 8 };
        let band = row.checked_mul(side)?;
        let mut taken = std::mem::take(&mut self.pending);
        let whole = taken.len().checked_div(band)?.checked_mul(band)?;
        let ready = if self.left == 0 { taken.len() } else { whole };
        self.pending = taken.split_off(ready);
        let tables = Tables::new();
        for lines in taken.chunks(band) {
            self.band(&tables, lines, row)?;
        }
        let whole = self.unsent.len().checked_div(PIECE)?.checked_mul(PIECE)?;
        let rest = self.unsent.split_off(whole);
        Some(std::mem::replace(&mut self.unsent, rest))
    }

    /// 残りのバイトを返して終える。行が足りなければ `None`。
    ///
    /// # 契約
    /// - 後: これまでの区切りと合わせて一つのファイル @test(sake_image::jpeg_write::tests::pieces_leave_when_windows_writes_them)
    #[must_use]
    pub fn finish(mut self) -> Option<Vec<u8>> {
        if self.left != 0 {
            return None;
        }
        self.entropy.finish(&mut self.unsent);
        self.unsent.extend([0xff, 0xd9]);
        Some(self.unsent)
    }

    /// MCU の一段 (`row` バイトの行が並ぶ `lines`) を符号にする。
    fn band(&mut self, tables: &Tables, lines: &[u8], row: usize) -> Option<()> {
        let height = u32::clamped(lines.len().checked_div(row)?);
        let parts = components(&Header { height, ..self.header }, lines);
        let color = parts.len() > 1;
        let side = if color { 16 } else { 8 };
        for x in 0..self.header.width.div_ceil(side) {
            for (index, part) in parts.iter().enumerate() {
                let across = if color && part.quantizer == Quantizer::Luma { 2_u32 } else { 1 };
                for down in 0..across {
                    for right in 0..across {
                        let block = At { x: x.saturating_mul(across).saturating_add(right), y: down };
                        self.entropy.block(&mut self.unsent, tables, (index, part.quantizer), part.coefficients(block));
                    }
                }
            }
        }
        Some(())
    }
}
