//! 行を受け取りながら書き出す。libjpeg と同じに、MCU の段がそろうたびに符号にし、ファイルは 64KiB の区切りごとに渡す。

use sake_num::{Clamped, host_len};
use sake_save::Save;

use super::entropy::{Entropy, Tables};
use super::plane::{At, components};
use super::{Custom, Header, prelude};

/// ファイルを渡す区切り。
const PIECE: usize = 0x1_0000;

/// 書けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 大きさか行の長さが合わない。
    Shape,
    /// ハフマン表を libjpeg が受けない。
    Table,
}

/// 書き出している JPEG。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Writer {
    header: Header,
    custom: Box<Custom>,
    /// まだ受け取っていない行の数。
    left: u32,
    /// MCU の段に足りない行。
    pending: Vec<u8>,
    entropy: Entropy,
    /// 作ったがまだ渡していないファイルのバイト。
    unsent: Vec<u8>,
}

impl Writer {
    /// `header` の絵を表 `custom` で書き始める。
    ///
    /// # Errors
    ///
    /// 幅か高さが 0 か 65535 を越えれば [`Fault::Shape`]。使う成分のハフマン表を libjpeg が受けなければ [`Fault::Table`]。
    ///
    /// # 契約
    /// - 後: 走査の見出しまでを持つ @test(sake_image::jpeg_write::tests::windows_files_are_reproduced)
    pub fn new(header: &Header, custom: &Custom) -> Result<Self, Fault> {
        if [header.width, header.height].iter().any(|&side| side == 0 || side > u32::from(u16::MAX)) {
            return Err(Fault::Shape);
        }
        let parts = header.pixels.components();
        Tables::new(custom, parts > 1).ok_or(Fault::Table)?;
        let dummy = components(&Header { width: 1, height: 1, ..*header }, custom, &vec![0; host_len(header.pixels.bytes())]);
        let unsent = prelude(header, custom, &dummy).ok_or(Fault::Shape)?;
        Ok(Writer { header: *header, custom: Box::new(custom.clone()), left: header.height, pending: Vec::new(), entropy: Entropy::new(parts), unsent })
    }

    /// 次の行を足し、書き出せるようになったファイルの区切りを返す。
    ///
    /// # Errors
    ///
    /// 行の途中で切れているか、高さを越えれば [`Fault::Shape`]。
    ///
    /// # 契約
    /// - 後: 返すのは 64KiB の倍数のバイトで、行の分け方でファイルは変わらない @test(sake_image::jpeg_write::tests::pieces_leave_when_windows_writes_them)
    pub fn rows(&mut self, rows: &[u8]) -> Result<Vec<u8>, Fault> {
        let row = host_len(self.header.width.checked_mul(self.header.pixels.bytes()).ok_or(Fault::Shape)?);
        if !rows.len().is_multiple_of(row) {
            return Err(Fault::Shape);
        }
        let added = u32::clamped(rows.len().checked_div(row).ok_or(Fault::Shape)?);
        self.left = self.left.checked_sub(added).ok_or(Fault::Shape)?;
        self.pending.extend_from_slice(rows);
        let [_, down] = self.header.mcu();
        let band = row.checked_mul(host_len(down.saturating_mul(8))).ok_or(Fault::Shape)?;
        let mut taken = std::mem::take(&mut self.pending);
        let whole = taken.len().checked_div(band).ok_or(Fault::Shape)?.saturating_mul(band);
        let ready = if self.left == 0 { taken.len() } else { whole };
        self.pending = taken.split_off(ready);
        let tables = Tables::new(&self.custom, self.header.pixels.components() > 1).ok_or(Fault::Table)?;
        for lines in taken.chunks(band) {
            self.band(&tables, lines, row)?;
        }
        let whole = (self.unsent.len() / PIECE).saturating_mul(PIECE);
        let rest = self.unsent.split_off(whole);
        Ok(std::mem::replace(&mut self.unsent, rest))
    }

    /// 残りのバイトを返して終える。
    ///
    /// # Errors
    ///
    /// 行が足りなければ [`Fault::Shape`]。
    ///
    /// # 契約
    /// - 後: これまでの区切りと合わせて一つのファイル @test(sake_image::jpeg_write::tests::pieces_leave_when_windows_writes_them)
    pub fn finish(mut self) -> Result<Vec<u8>, Fault> {
        if self.left != 0 {
            return Err(Fault::Shape);
        }
        self.entropy.finish(&mut self.unsent);
        self.unsent.extend([0xff, 0xd9]);
        Ok(self.unsent)
    }

    /// MCU の一段 (`row` バイトの行が並ぶ `lines`) を符号にする。
    fn band(&mut self, tables: &Tables, lines: &[u8], row: usize) -> Result<(), Fault> {
        let height = u32::clamped(lines.len().checked_div(row).ok_or(Fault::Shape)?);
        let parts = components(&Header { height, ..self.header }, &self.custom, lines);
        let [across, _] = self.header.mcu();
        for x in 0..self.header.width.div_ceil(across.saturating_mul(8)) {
            for (index, part) in parts.iter().enumerate() {
                let [wide, high] = part.factors;
                for down in 0..high {
                    for right in 0..wide {
                        let block = At { x: x.saturating_mul(wide).saturating_add(right), y: down };
                        self.entropy.block(&mut self.unsent, tables, (index, part.quantizer), part.coefficients(block));
                    }
                }
            }
        }
        Ok(())
    }
}
