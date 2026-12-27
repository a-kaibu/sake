//! ハフマン符号の流れの読み取り。

use super::*;

/// ビットの読み手。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Bits {
    /// 次に読むバイトの位置。
    #[save(1)]
    pub(crate) at: u64,
    /// 読んだビット。下の `left` 個が残り。
    #[save(2)]
    pub(crate) held: u64,
    /// 残りのビットの数。
    #[save(3)]
    pub(crate) left: u32,
    /// 印に当たって、もうバイトを足さない。
    #[save(4)]
    pub(crate) marked: bool,
}

impl Bits {
    /// 次の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: そのバイト @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn byte(&mut self, data: &[u8]) -> Result<u8, Stop> {
        let byte = usize::try_from(self.at).ok().and_then(|at| data.get(at)).copied().ok_or(Stop::More)?;
        self.at = self.at.saturating_add(1);
        Ok(byte)
    }

    /// 残りが 25 ビット以上になるまで足す。流れの終わりは印と同じに扱う。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、ビットが足りないまま印か終わりに当たれば `Cut` @test(sake_image::file::jpeg::consume::tests::a_cut_file_has_all_of_its_rows) @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 印の前まで足す @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn fill(&mut self, data: &[u8], ended: bool, need: u32) -> Result<(), Stop> {
        while !self.marked && self.left < ENOUGH {
            match self.stuffed(data) {
                Ok(Some(byte)) => {
                    self.held = (self.held << 8) | u64::from(byte);
                    self.left = self.left.saturating_add(8);
                }
                Ok(None) => self.marked = true,
                Err(Stop::More) if ended => self.marked = true,
                Err(stop) => return Err(stop),
            }
        }
        if need > self.left { Err(Stop::Cut) } else { Ok(()) }
    }

    /// 走査の次の 1 バイト。印に当たれば `None`。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: `FF 00` は `FF` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn stuffed(&mut self, data: &[u8]) -> Result<Option<u8>, Stop> {
        let byte = self.byte(data)?;
        if byte == 0xff && self.byte(data)? != 0 {
            return Ok(None);
        }
        Ok(Some(byte))
    }

    /// 残りの先頭の `count` ビットの値。読み進めない。
    ///
    /// # 契約
    /// - 前: `count` は残り以下で 16 以下 @caller
    /// - 後: 上の桁から読んだ値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn peek(&self, count: u32) -> u32 {
        // 数は 16 以下。
        let mask = (1_u64 << count.min(16)).saturating_sub(1);
        let [a, b, c, d, ..] = ((self.held >> self.left.saturating_sub(count).min(63)) & mask).to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }

    /// `count` ビット読む。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 読んだ値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn take(&mut self, data: &[u8], ended: bool, count: u32) -> Result<u32, Stop> {
        if self.left < count {
            self.fill(data, ended, count)?;
        }
        let value = self.peek(count);
        self.left = self.left.saturating_sub(count);
        Ok(value)
    }

    /// `table` の符号を一つ読む。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、表に無い符号は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 符号の値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn symbol(&mut self, data: &[u8], ended: bool, table: &Table) -> Result<u8, Stop> {
        if self.left < LOOK {
            self.fill(data, ended, 0)?;
        }
        let mut length = 1;
        if self.left >= LOOK {
            let look = self.peek(LOOK);
            for length in 1..=LOOK {
                if let Some(symbol) = table.symbol(length, look >> LOOK.saturating_sub(length)) {
                    self.left = self.left.saturating_sub(length);
                    return Ok(symbol);
                }
            }
            length = LOOK.saturating_add(1);
        }
        let mut code = self.take(data, ended, length)?;
        loop {
            if let Some(symbol) = table.symbol(length, code) {
                return Ok(symbol);
            }
            if length >= 16 {
                return Err(Stop::Unmeasured);
            }
            code = (code << 1) | self.take(data, ended, 1)?;
            length = length.saturating_add(1);
        }
    }

    /// ブロックを一つ読み越える。
    ///
    /// # 契約
    /// - 拒む: バイトが届いていなければ `More`、壊れた符号は `Unmeasured` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 直流と交流の係数の後 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(crate) fn block(&mut self, data: &[u8], ended: bool, (plain, runs): (&Table, &Table), sink: &mut impl FnMut(u32, i32)) -> Result<(), Stop> {
        let size = self.symbol(data, ended, plain)?;
        if size > 16 {
            return Err(Stop::Unmeasured);
        }
        let value = if size > 0 { extended(self.take(data, ended, u32::from(size))?, u32::from(size)) } else { 0 };
        sink(0, value);
        let mut k = 1_u32;
        while k < 64 {
            let code = self.symbol(data, ended, runs)?;
            let (run, size) = (u32::from(code >> 4), u32::from(code & 15));
            if size == 0 {
                if run != 15 {
                    break;
                }
                k = k.saturating_add(16);
                continue;
            }
            k = k.saturating_add(run);
            sink(k, extended(self.take(data, ended, size)?, size));
            k = k.saturating_add(1);
        }
        Ok(())
    }

    /// 再開の印を越える。
    ///
    /// # 契約
    /// - 拒む: 印が届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::restart_markers_are_passed)
    /// - 後: 残りのビットを捨てて、印の後 @test(sake_image::file::jpeg::consume::tests::restart_markers_are_passed)
    pub(crate) fn resume(&mut self, data: &[u8]) -> Result<(), Stop> {
        self.left = 0;
        if !self.marked {
            loop {
                if self.byte(data)? != 0xff {
                    continue;
                }
                let mut code = self.byte(data)?;
                while code == 0xff {
                    code = self.byte(data)?;
                }
                if code != 0 {
                    break;
                }
            }
        }
        self.marked = false;
        Ok(())
    }
}

/// `size` ビットの値 `raw` の表す数。上の桁が 0 なら負の数。
///
/// # 契約
/// - 後: -(2^size - 1) から 2^size - 1 @test(sake_image::file::jpeg::cut::tests::a_cut_file_is_completed_with_gray_blocks)
pub(super) fn extended(raw: u32, size: u32) -> i32 {
    let raw = i64::from(raw);
    let half = 1_i64 << size.min(31).saturating_sub(1);
    let value = if raw < half { raw.saturating_sub(half.saturating_mul(2).saturating_sub(1)) } else { raw };
    match i32::try_from(value) {
        Ok(value) => value,
        Err(core::num::TryFromIntError { .. }) => 0,
    }
}

/// ハフマン符号の表。
#[derive(Clone, Debug, Default)]
pub(crate) struct Table {
    /// 長さごとの符号の数 (長さ 1 から 16)。
    pub(super) counts: [u8; 16],
    /// 符号の順の値。
    pub(super) symbols: Vec<u8>,
}

impl Table {
    /// `length` ビットの符号 `code` の値。
    ///
    /// # 契約
    /// - 拒む: その長さに無い符号は `None` @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    /// - 後: 正準の順の値 @test(sake_image::file::jpeg::consume::tests::rows_need_more_of_the_file_as_they_go_down)
    pub(super) fn symbol(&self, length: u32, code: u32) -> Option<u8> {
        let mut first = 0_u32;
        let mut index = 0_u32;
        for (bits, &count) in (1..=length).zip(&self.counts) {
            let count = u32::from(count);
            if bits == length {
                let offset = code.checked_sub(first).filter(|&offset| offset < count)?;
                return self.symbols.get(usize::try_from(index.checked_add(offset)?).ok()?).copied();
            }
            index = index.saturating_add(count);
            first = first.saturating_add(count).saturating_mul(2);
        }
        None
    }
}
