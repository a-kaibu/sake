//! PNG の塊を順に読む。

use sake_num::{Absent, OrAbsent};

use super::*;

impl Opening {
    /// 位置 `at` の塊へ進む。見出しと CRC が流れに収まらなければ断る。
    ///
    /// # 契約
    /// - 後: 見出しの位置への移動か、断り @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    pub(super) const fn walk(&mut self, at: u64) -> Next {
        if at.saturating_add(12) > self.size {
            return self.leave(UNKNOWN_FORMAT);
        }
        self.at = at;
        self.ask(Stage::AtHeader, Ask::Go { at })
    }

    /// 塊の見出しを読んだ後。
    ///
    /// # 契約
    /// - 後: 中身への移動、次の塊、結果のどれか @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    pub(super) fn headed(&mut self, bytes: &[u8]) -> Next {
        for (held, byte) in self.header.iter_mut().zip(bytes) {
            *held = *byte;
        }
        let kind = self.kind();
        if kind == *b"IDAT" {
            // 画素の後で PLTE を探している間の IDAT は、見出しだけで飛ばす。
            return if self.pixels.is_some() { self.walk(self.after()) } else { self.pixels() };
        }
        if kind == *b"IEND" || self.after() > self.size {
            return self.leave(UNKNOWN_FORMAT);
        }
        self.chunks.push(Chunk { at: self.at, header: self.header, body: Vec::new() });
        if kind == *b"PLTE" && self.pixels.is_some() {
            let (at, len) = (self.at, self.length());
            return self.ask(Stage::AtPalette { at, len }, Ask::Go { at });
        }
        if kind == *b"PLTE" {
            self.palette = Some((self.at, self.length()));
            return self.walk(self.after());
        }
        self.ask(Stage::AtData, Ask::Go { at: self.at.saturating_add(8) })
    }

    /// 塊の中身と CRC を読んだ後。IHDR は 1 バイトも読めないときは進み、途中までしか読めなければ断る。
    ///
    /// # 契約
    /// - 後: 次の塊か、断り @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    pub(super) fn filled(&mut self, bytes: &[u8]) -> Next {
        if self.kind() == *b"IHDR" {
            if !bytes.is_empty() && bytes.len() < HEADER_DATA {
                return self.leave(UNKNOWN_FORMAT);
            }
            self.color = bytes.get(9).copied();
        }
        if let Some(chunk) = self.chunks.last_mut() {
            chunk.body = bytes.to_vec();
        }
        self.walk(self.after())
    }

    /// 最初の IDAT に着いた後。索引の色は、ここで PLTE の塊を丸ごと読む。PLTE がまだ無ければ、後ろの塊を読み進めて探す。
    ///
    /// # 契約
    /// - 拒む: IHDR の中身を読めていないのに PLTE があれば `UNKNOWN_FORMAT` @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    /// - 後: PLTE への移動か、結果 @test(sake_windowscodecs_core::incoming::tests::a_palette_is_read_after_the_pixels_are_found)
    pub(super) fn pixels(&mut self) -> Next {
        match (self.palette, self.color) {
            (Some(_), None) => self.leave(UNKNOWN_FORMAT),
            (Some((at, len)), Some(INDEXED)) => self.ask(Stage::AtPalette { at, len }, Ask::Go { at }),
            (None, Some(INDEXED)) => {
                self.pixels = Some((self.header, self.at));
                self.walk(self.after())
            }
            (Some(_) | None, _) => self.opened(),
        }
    }

    /// 読んだもの。
    ///
    /// # 契約
    /// - 後: 読んだ塊と IDAT の見出し @test(sake_windowscodecs_core::incoming::tests::a_palette_is_read_after_the_pixels_are_found)
    pub(super) fn opened(&mut self) -> Next {
        let (pixels, at) = self.pixels.absent(Absent::Unset, (self.header, self.at));
        Next::Opened(Opened { base: self.base, size: self.size, chunks: core::mem::take(&mut self.chunks), pixels, at })
    }

    /// 今の見出しの塊の中身の長さ。
    ///
    /// # 契約
    /// - 後: 見出しの先頭の 4 バイト @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    pub(super) const fn length(&self) -> u32 {
        let [a, b, c, d, _, _, _, _] = self.header;
        u32::from_be_bytes([a, b, c, d])
    }

    /// 今の見出しの塊の名前。
    ///
    /// # 契約
    /// - 後: 見出しの後の 4 バイト @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    pub(super) const fn kind(&self) -> [u8; 4] {
        let [_, _, _, _, a, b, c, d] = self.header;
        [a, b, c, d]
    }

    /// 次の塊の位置。
    ///
    /// # 契約
    /// - 後: 今の塊の見出し・中身・CRC の次 @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    pub(super) fn after(&self) -> u64 {
        self.at.saturating_add(12).saturating_add(u64::from(self.length()))
    }
}
