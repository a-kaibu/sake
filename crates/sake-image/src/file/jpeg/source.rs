//! JPEG のファイルのバイトと、エントロピー符号のビット。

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
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) const fn new(data: &'a [u8]) -> Source<'a> {
        Source { data, at: 0, marker: None }
    }

    /// 次の 1 バイト。
    ///
    /// # 契約
    /// - 後: ファイルのバイト。終わりの後は `FF` と `D9` の繰り返し @test(cut_jpegs_end_with_the_end_marker)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> u8)]
    pub(super) fn byte(&mut self) -> u8 {
        let byte = match self.data.get(self.at) {
            Some(&byte) => byte,
            None if self.at.wrapping_sub(self.data.len()).is_multiple_of(2) => 0xff,
            None => 0xd9,
        };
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

    /// エントロピー符号の次の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 印に当たれば、それを扱っていない印にして `None`。扱っていない印があるうちも `None` @test(cut_jpegs_end_with_the_end_marker)
    /// - 後: 詰め物を除いたバイト @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    pub(super) fn coded(&mut self) -> Option<u8> {
        if self.marker.is_some() {
            return None;
        }
        let byte = self.byte();
        if byte != 0xff {
            return Some(byte);
        }
        let mut code = self.byte();
        while code == 0xff {
            code = self.byte();
        }
        if code == 0 {
            Some(0xff)
        } else {
            self.marker = Some(code);
            None
        }
    }

    /// やり直しの印 (RST) を `wanted` 番目として越える。
    ///
    /// # 契約
    /// - 後: 待つ印ならそれを扱い終える。違えば、少し後の印と走査の終わりの印は残し、少し前の印と知らない印は飛ばし、離れた印は扱い終えたとみなす @test(lost_restarts_are_found_again)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番目は 8 で割った余りだけを使う
    #[flux_rs::spec(fn(&mut Self, u8))]
    pub(super) fn restart(&mut self, wanted: u8) {
        let mut marker = match self.marker {
            Some(marker) => marker,
            None => self.next_marker(),
        };
        loop {
            // 0 は待つ印、1 と 2 は少し後、6 と 7 は少し前。
            let ahead = marker.wrapping_sub(0xd0).wrapping_sub(wanted) & 7;
            match marker {
                0..=0xbf => {}
                0xd0..=0xd7 if ahead == 6 || ahead == 7 => {}
                0xd0..=0xd7 if ahead != 1 && ahead != 2 => {
                    self.marker = None;
                    return;
                }
                _ => return,
            }
            marker = self.next_marker();
        }
    }
}
