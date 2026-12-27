//! 読み手が持つ窓の位置。

use super::*;

/// GIF を読む [`BLOCK`] バイトの置き場。
pub(super) struct Window {
    /// ファイルの長さ。
    pub(super) len: usize,
    /// 次に使うバイト。
    pub(super) at: usize,
    /// 置き場にあるバイトの終わり (流れの位置)。
    pub(super) end: usize,
}

impl Window {
    /// `count` バイトを使う。置き場に足りなければ、使っていないバイトを前へ詰めて置き場を満たす。
    ///
    /// # 契約
    /// - 後: 使ったバイトの初め。置き場の終わりはそこから [`BLOCK`] バイト以内 @test(headers_are_read_as_windows)
    #[flux_rs::spec(fn(&mut Self, usize) -> usize)]
    pub(super) fn used(&mut self, count: usize) -> usize {
        let start = self.at;
        self.at = start.saturating_add(count);
        if self.at > self.end {
            self.end = self.len.min(start.saturating_add(BLOCK));
        }
        start
    }

    /// `count` バイトを読まずに飛ばす。置き場を越えれば、次は飛んだ先から読む。
    ///
    /// # 契約
    /// - 後: 次に使うのは飛んだ先のバイト @test(headers_are_read_as_windows)
    #[flux_rs::spec(fn(&mut Self, usize))]
    pub(super) fn jump(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
        self.end = self.end.max(self.at.min(self.len));
    }

    /// 小さい塊の並びを、長さ 0 の塊まで飛ばす。`peeks` なら初めの塊の一バイト目は読む。
    ///
    /// # 契約
    /// - 後: 次に使うのは長さ 0 の塊の後のバイト @test(headers_are_read_as_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], bool))]
    pub(super) fn pass(&mut self, data: &[u8], peeks: bool) {
        let mut peeks = peeks;
        while let Some(&count) = data.get(self.used(1)) {
            if count == 0 {
                return;
            }
            let peeked = usize::from(peeks);
            self.used(peeked);
            self.jump(usize::from(count).saturating_sub(peeked));
            peeks = false;
        }
    }

    /// 旗の下の 3 ビットの大きさの色の表を使う。
    ///
    /// # 契約
    /// - 後: 旗の上のビットがあれば、次に使うのは表の後のバイト @test(headers_are_read_as_windows)
    #[flux_rs::spec(fn(&mut Self, u8))]
    pub(super) fn table(&mut self, flags: u8) {
        if flags & 0x80 != 0 {
            self.used(6_usize.wrapping_shl(u32::from(flags & 7)));
        }
    }

    /// 拡張の区画を飛ばして、次の絵の印か、絵でない物を使う。
    ///
    /// # 契約
    /// - 後: 絵の印なら真。次に使うのは印の後のバイト @test(headers_are_read_as_windows) @test(sake::guests wichalf::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> bool)]
    pub(super) fn shot(&mut self, data: &[u8]) -> bool {
        loop {
            match data.get(self.used(1)).copied() {
                Some(0) => {}
                Some(0x21) => {
                    let label = data.get(self.used(1)).copied();
                    if label == Some(0xf9) {
                        self.jump(5);
                    } else {
                        let body = data.get(self.at..).absent(Absent::PastEnd, &[]);
                        let repeats = label.is_some_and(|label| super::super::gif::loops(label, body).is_some());
                        if label == Some(0xff) && body.first() == Some(&11) {
                            // 名前の長さが 11 の応用は、名前を読む。
                            self.used(1);
                            self.used(11);
                        }
                        if repeats && data.get(self.at) == Some(&0) {
                            // 回数の塊の無い繰り返しは、初めの 0 を終わりの印と見ない。
                            self.used(1);
                        }
                        self.pass(data, repeats);
                    }
                }
                found => return found == Some(0x2c),
            }
        }
    }

}

impl Window {
    /// 絵の印の後の、見出し・色の表・符号の長さを使う。
    ///
    /// # 契約
    /// - 後: 次に使うのは画素の小さい塊 @test(headers_are_read_as_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(super) fn head(&mut self, data: &[u8]) {
        let head = self.used(9);
        self.table(data.get(head.saturating_add(8)).copied().absent(Absent::PastEnd, 0));
        self.used(1);
    }
}
