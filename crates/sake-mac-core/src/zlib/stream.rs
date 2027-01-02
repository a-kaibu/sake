//! LP64 の `z_stream` (112 バイト) の欄。

use sake_num::low_word;

use super::pass::Pass;

/// 構造体の大きさ。
pub const SIZE: usize = 112;

/// libz が読み書きする欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stream {
    /// `next_in`
    pub next_in: u64,
    /// `avail_in`
    pub avail_in: u32,
    /// `total_in`
    pub total_in: u64,
    /// `next_out`
    pub next_out: u64,
    /// `avail_out`
    pub avail_out: u32,
    /// `total_out`
    pub total_out: u64,
    /// `msg`
    pub msg: u64,
    /// `state`
    pub state: u64,
    /// `zalloc`
    pub zalloc: u64,
    /// `zfree`
    pub zfree: u64,
    /// `data_type`
    pub data_type: i32,
    /// `adler`
    pub adler: u64,
}

/// 欄の位置。
const NEXT_IN: usize = 0;
const AVAIL_IN: usize = 8;
const TOTAL_IN: usize = 16;
const NEXT_OUT: usize = 24;
const AVAIL_OUT: usize = 32;
const TOTAL_OUT: usize = 40;
const MSG: usize = 48;
const STATE: usize = 56;
const ZALLOC: usize = 64;
const ZFREE: usize = 72;
const DATA_TYPE: usize = 88;
const ADLER: usize = 96;

/// `bytes` の `at` からの `N` バイト。
fn field<const N: usize>(bytes: &[u8; SIZE], at: usize) -> [u8; N] {
    let mut out = [0; N];
    for (to, from) in out.iter_mut().zip(bytes.iter().skip(at)) {
        *to = *from;
    }
    out
}

/// `bytes` の `at` からに `value` を置く。
fn put(bytes: &mut [u8; SIZE], at: usize, value: &[u8]) {
    for (to, from) in bytes.iter_mut().skip(at).zip(value) {
        *to = *from;
    }
}

impl Stream {
    /// ゲストの構造体から欄を読む。
    ///
    /// # 契約
    /// - 後: [`Stream::store`] の逆 @test(fields_survive_a_round_trip)
    #[must_use]
    pub fn read(bytes: &[u8; SIZE]) -> Stream {
        let long = |at| u64::from_le_bytes(field(bytes, at));
        let short = |at| u32::from_le_bytes(field(bytes, at));
        Stream {
            next_in: long(NEXT_IN),
            avail_in: short(AVAIL_IN),
            total_in: long(TOTAL_IN),
            next_out: long(NEXT_OUT),
            avail_out: short(AVAIL_OUT),
            total_out: long(TOTAL_OUT),
            msg: long(MSG),
            state: long(STATE),
            zalloc: long(ZALLOC),
            zfree: long(ZFREE),
            data_type: i32::from_le_bytes(field(bytes, DATA_TYPE)),
            adler: long(ADLER),
        }
    }

    /// 欄を構造体に書く。欄の無い所 (`opaque` と詰め物と `reserved`) は変えない。
    ///
    /// # 契約
    /// - 後: 欄の無いバイトはそのまま @test(fields_survive_a_round_trip)
    pub fn store(&self, bytes: &mut [u8; SIZE]) {
        put(bytes, NEXT_IN, &self.next_in.to_le_bytes());
        put(bytes, AVAIL_IN, &self.avail_in.to_le_bytes());
        put(bytes, TOTAL_IN, &self.total_in.to_le_bytes());
        put(bytes, NEXT_OUT, &self.next_out.to_le_bytes());
        put(bytes, AVAIL_OUT, &self.avail_out.to_le_bytes());
        put(bytes, TOTAL_OUT, &self.total_out.to_le_bytes());
        put(bytes, MSG, &self.msg.to_le_bytes());
        put(bytes, STATE, &self.state.to_le_bytes());
        put(bytes, ZALLOC, &self.zalloc.to_le_bytes());
        put(bytes, ZFREE, &self.zfree.to_le_bytes());
        put(bytes, DATA_TYPE, &self.data_type.to_le_bytes());
        put(bytes, ADLER, &self.adler.to_le_bytes());
    }

    /// `inflate` が番地の無い入れ物を拒むか。
    ///
    /// # 契約
    /// - 後: 出力の番地が無いか、読むものがあるのに入力の番地が無い @test(a_missing_buffer_is_refused)
    #[must_use]
    pub const fn lacks_a_buffer(&self) -> bool {
        self.next_out == 0 || (self.next_in == 0 && self.avail_in != 0)
    }

    /// `pass` の読んだ数と書いた数だけ進んだ後の欄。
    ///
    /// # 契約
    /// - 後: 番地と数は同じだけ進む (32 ビットの欄は下の桁) @test(progress_moves_every_counter)
    #[must_use]
    pub const fn advanced(self, pass: &Pass) -> Stream {
        let (used, made) = (pass.used, pass.made);
        Stream {
            next_in: self.next_in.wrapping_add(used),
            avail_in: self.avail_in.wrapping_sub(low_word(used)),
            total_in: self.total_in.wrapping_add(used),
            next_out: self.next_out.wrapping_add(made),
            avail_out: self.avail_out.wrapping_sub(low_word(made)),
            total_out: self.total_out.wrapping_add(made),
            ..self
        }
    }
}
