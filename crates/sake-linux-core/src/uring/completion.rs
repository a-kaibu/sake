//! 答え (`struct io_uring_cqe`)。

/// `IORING_CQE_F_MORE`: 同じ要求の答えが続く。
pub const MORE: u32 = 1 << 1;

/// 答え一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completion {
    /// 要求が持たせた値。
    pub user_data: u64,
    /// 結果。失敗は errno の符号を変えたもの。
    pub result: i32,
    /// `IORING_CQE_F_*`。
    pub flags: u32,
    /// この答えで先へ進む鎖の番号。
    pub chain: Option<u64>,
    /// 完了の輪に置かない (`IOSQE_CQE_SKIP_SUCCESS`)。鎖を進めるのには使う。
    pub hidden: bool,
}

impl Completion {
    /// 16 バイトの並び。
    ///
    /// # 契約
    /// - 後: `user_data`・`res`・`flags` の順 @test(sake-linux-core uring::tests::completions_are_laid_out_as_linux_does)
    #[must_use]
    pub const fn bytes(self) -> [u8; 16] {
        let [a, b, c, d, e, f, g, h] = self.user_data.to_le_bytes();
        let [i, j, k, l] = self.result.to_le_bytes();
        let [m, n, o, p] = self.flags.to_le_bytes();
        [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
    }
}
