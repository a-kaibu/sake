//! 繰り返す recvmsg が、選んだバッファに置く形 (`struct io_uring_recvmsg_out`)。Linux 6.8 の `io_recvmsg_multishot` による。
//! 見出し 16 バイト、名前の場所、補助の内容の場所、本体の順に並ぶ。

use crate::errno::Errno;

/// `struct io_uring_recvmsg_out` のバイト数。
pub const HEADER_BYTES: u32 = 16;

/// 受け付けで `msghdr` から読んだ、名前と補助の内容の場所の長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Framing {
    name: u32,
    control: u64,
}

/// `msghdr` の、場所の長さの欄。
#[derive(Clone, Copy, Debug)]
pub struct Rooms {
    /// `msg_namelen` の欄そのもの (番地が 0 でも場所を取る)。
    pub name: u32,
    /// `msg_controllen`。
    pub control: u64,
}

impl Framing {
    /// 場所の長さを確かめる。
    ///
    /// # 契約
    /// - 拒む: 名前の長さが `int` で負か、見出しと場所の和が `int` を超えれば EOVERFLOW
    /// - 後: 頼まれたとおりの場所 @test(sake-linux-core uring::tests::rings::framed_messages_are_laid_out_as_linux_does)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn new(Rooms { name, control }: Rooms) -> Result<Framing, Errno> {
        if name.cast_signed() < 0 {
            return Err(Errno::Overflow);
        }
        // (カーネルは補助の長さを `int` に切ってから足す)
        let [a, b, c, d, ..] = control.to_le_bytes();
        HEADER_BYTES.cast_signed().checked_add(name.cast_signed()).and_then(|sum| sum.checked_add(i32::from_le_bytes([a, b, c, d]))).ok_or(Errno::Overflow)?;
        Ok(Framing { name, control })
    }

    /// 名前の場所の長さ。
    #[must_use]
    pub const fn name(self) -> u32 {
        self.name
    }

    /// 補助の内容の場所の長さ。
    #[must_use]
    pub const fn control(self) -> u64 {
        self.control
    }

    /// 本体より前の長さ。
    #[must_use]
    pub fn before_payload(self) -> u64 {
        u64::from(HEADER_BYTES).saturating_add(self.name.into()).saturating_add(self.control)
    }

    /// `length` バイトのバッファの、本体の場所の長さ。
    ///
    /// # 契約
    /// - 拒む: 本体より前が入らなければ EFAULT
    /// - 後: 残りの長さ @test(sake-linux-core uring::tests::rings::framed_messages_are_laid_out_as_linux_does)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn payload(self, length: u32) -> Result<u32, Errno> {
        u64::from(length).checked_sub(self.before_payload()).and_then(|rest| u32::try_from(rest).ok()).ok_or(Errno::BadAddress)
    }
}

/// 受けた後に見出しに書く値。
#[derive(Clone, Copy, Debug)]
pub struct Received {
    /// 送り手の番地の長さ。
    pub name: u32,
    /// 書いた補助の内容の長さ。
    pub control: u32,
    /// ソケットの受けが答えた長さ。
    pub payload: u32,
    /// `msg_flags`。
    pub flags: u32,
}

impl Received {
    /// 見出しの 16 バイト。
    ///
    /// # 契約
    /// - 後: 4 つの欄の順に並ぶ @test(sake-linux-core uring::tests::rings::framed_messages_are_laid_out_as_linux_does)
    #[must_use]
    pub fn header(self) -> [u8; 16] {
        let mut bytes = [0; 16];
        for (field, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.name, self.control, self.payload, self.flags]) {
            *field = value.to_le_bytes();
        }
        bytes
    }
}
