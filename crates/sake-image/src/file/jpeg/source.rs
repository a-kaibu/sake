//! JPEG のファイルのバイト。

use sake_num::{Absent, OrAbsent as _};

/// ファイルのバイト。終わりを越えると、絵の終わりの印 (`FF D9`) が続くとみなす。
#[derive(Clone, Copy, Debug)]
pub(super) struct Source<'a> {
    data: &'a [u8],
    at: usize,
    /// 読んだが、まだ扱っていない印。
    pub(super) marker: Option<u8>,
}

impl<'a> Source<'a> {
    /// `data` の初めから。
    ///
    /// # 契約
    /// - 後: 扱っていない印の無い、初めの位置 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    pub(super) const fn new(data: &'a [u8]) -> Source<'a> {
        Source { data, at: 0, marker: None }
    }

    /// 次の 1 バイト。
    ///
    /// # 契約
    /// - 後: ファイルのバイト。終わりの後は `FF` と `D9` の繰り返し @test(broken_jpegs_answer_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> u8)]
    pub(super) fn byte(&mut self) -> u8 {
        let past = if self.at.wrapping_sub(self.data.len()).is_multiple_of(2) { 0xff } else { 0xd9 };
        let byte = self.data.get(self.at).copied().absent(Absent::PastEnd, past);
        self.at = self.at.saturating_add(1);
        byte
    }

    /// 次の 2 バイト (大きい桁から)。
    ///
    /// # 契約
    /// - 後: 16 ビットの値 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> u16)]
    pub(super) fn word(&mut self) -> u16 {
        let high = self.byte();
        u16::from_be_bytes([high, self.byte()])
    }

    /// `count` バイト進む。
    ///
    /// # 契約
    /// - 後: 終わりを越えてもよい @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, usize))]
    pub(super) const fn skip(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
    }

    /// 次の印まで進み、扱っていない印にする。
    ///
    /// # 契約
    /// - 後: 印でないバイトと、印の前の余りの `FF` を飛ばした印 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> u8)]
    pub(super) fn next_marker(&mut self) -> u8 {
        loop {
            while self.byte() != 0xff {}
            let mut code = self.byte();
            while code == 0xff {
                code = self.byte();
            }
            if code != 0 {
                self.marker = Some(code);
                return code;
            }
        }
    }
}
