//! zlib の inflate の安全な包み。zlib と同じ順に読み、`z_stream` の利用者に見える値 (`data_type`・`adler`・`msg`) も返す。
//!
//! zlib-rs の安全な API は `data_type` を見せないので、zlib と同じ形の API (libz-rs-sys) をここだけで呼ぶ。

use std::ffi::{CStr, c_int, c_uint};
use std::mem::size_of;

use libz_rs_sys::{inflate, inflateCopy, inflateEnd, inflateInit_, z_stream, zlibVersion};
use sake_num::{Absent, OrAbsent as _, host_len, len32};

/// zlib に一度に見せる長さ (`c_uint` に入る分まで)。
fn offer(length: usize) -> c_uint {
    len32(length).absent(Absent::OutOfRange, c_uint::MAX)
}

/// 一回の `inflate` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// `inflate` の戻り値。
    pub code: i32,
    /// 読んだ入力のバイト数。
    pub used: usize,
    /// 書いた出力のバイト数。
    pub made: usize,
    /// `strm->adler`。
    pub adler: u32,
    /// `strm->data_type`。
    pub data_type: i32,
    /// `strm->msg` (NULL なら `None`)。
    pub message: Option<&'static CStr>,
}

/// zlib の見出しから読む inflate の流れ一つ。
pub struct Inflater {
    /// zlib は流れの番地を覚えるので、動かない場所に置く。
    stream: Box<z_stream>,
}

/// 流れが壊れているか、写せなかったときの戻り値 (`Z_STREAM_ERROR`)。
pub const STREAM_ERROR: i32 = -2;

impl Inflater {
    /// 新しい流れ。用意できなければ `None` (メモリが足りない)。
    ///
    /// # 契約
    /// - 後: `inflateInit` した直後の流れ @test(steps_match_a_single_call_of_zlib_rs)
    #[must_use]
    pub fn new() -> Option<Inflater> {
        let mut stream = Box::new(z_stream::default());
        let size = c_int::try_from(size_of::<z_stream>()).ok()?;
        // SAFETY: stream は初期値の z_stream を指し、版の文字列と大きさはこのライブラリのもの
        let code = unsafe { inflateInit_(&raw mut *stream, zlibVersion(), size) };
        (code == 0).then_some(Inflater { stream })
    }

    /// `input` を読んで `output` に書く (`Z_NO_FLUSH`)。一度に扱うのは、それぞれ `c_uint` に入るバイト数まで。
    ///
    /// # 契約
    /// - 後: 読んだ数と書いた数は渡した長さ以下で、書いたバイトは流れの中身 @test(steps_match_a_single_call_of_zlib_rs)
    pub fn step(&mut self, input: &[u8], output: &mut [u8]) -> Stepped {
        let offered = offer(input.len());
        let room = offer(output.len());
        self.stream.next_in = input.as_ptr();
        self.stream.avail_in = offered;
        self.stream.next_out = output.as_mut_ptr();
        self.stream.avail_out = room;
        // SAFETY: 流れは new か inflateCopy が用意した。next_in と next_out は、この呼び出しの間生きている
        // 二つの借用の先を指し、avail_in と avail_out はその長さ以下
        let code = unsafe { inflate(&raw mut *self.stream, 0) };
        let message = (!self.stream.msg.is_null()).then(|| {
            // SAFETY: msg は NULL でなければ、ライブラリの中の 0 で終わる定数の文字列を指す
            unsafe { CStr::from_ptr(self.stream.msg) }
        });
        // (`uLong` の幅はホストで違う。Adler-32 は下の 32 ビット)
        let [a, b, c, d, ..] = self.stream.adler.to_le_bytes();
        Stepped {
            code,
            used: host_len(offered.saturating_sub(self.stream.avail_in)),
            made: host_len(room.saturating_sub(self.stream.avail_out)),
            adler: u32::from_le_bytes([a, b, c, d]),
            data_type: self.stream.data_type,
            message,
        }
    }

    /// 同じ所まで読んだ、別の流れ (`inflateCopy`)。写せなければ `None`。
    ///
    /// # 契約
    /// - 後: 写しは元と同じ続きを出し、互いに影響しない @test(a_copy_continues_like_the_original)
    #[must_use]
    pub fn copied(&self) -> Option<Inflater> {
        let mut stream = Box::new(z_stream::default());
        // SAFETY: 元の流れは new か inflateCopy が用意した。写し先は初期値の z_stream
        let code = unsafe { inflateCopy(&raw mut *stream, &raw const *self.stream) };
        (code == 0).then_some(Inflater { stream })
    }
}

impl Drop for Inflater {
    fn drop(&mut self) {
        // SAFETY: 流れは new か inflateCopy が用意したもので、終わらせるのはここだけ
        let code = unsafe { inflateEnd(&raw mut *self.stream) };
        debug_assert_eq!(code, 0);
    }
}

impl std::fmt::Debug for Inflater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inflater").field("total_in", &self.stream.total_in).field("total_out", &self.stream.total_out).finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
