//! ファイルの上の流れの STATSTG に入れる時刻。

/// ファイルの時刻 (FILETIME)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 書いた時刻。
    pub written: u64,
    /// 作った時刻。
    pub created: u64,
    /// 触れた時刻。
    pub accessed: u64,
}

/// 流れの STATSTG `status` に、mtime・ctime・atime の順の時刻を入れる。
///
/// # 契約
/// - 後: 16 バイト目から書いた・作った・触れた時刻 @test(sake_windowscodecs_core::stream::io::tests::a_stat_gives_the_size)
pub(super) fn stamped(mut status: [u8; sake_ole32_core::stat::STATSTG], times: Times) -> [u8; sake_ole32_core::stat::STATSTG] {
    // mtime は 16 バイト目から。
    let words = status.as_chunks_mut::<8>().0.iter_mut().skip(2);
    for (word, time) in words.zip([times.written, times.created, times.accessed]) {
        *word = time.to_le_bytes();
    }
    status
}
