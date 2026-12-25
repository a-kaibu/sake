//! `write` の行き先と `lseek` の基点の決め方。ファイルの層もメモリも呼ばない計算。

use sake_core::host::Stream;
use sake_files::Whence;

/// 書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sink {
    /// ホストの標準出力か標準エラー出力。
    Host(Stream),
    /// 記述子の位置へ。
    Here,
    /// この位置へ (`pwrite`)。
    At(i64),
}

/// 書けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unwritable {
    /// 読むだけの外の口 (EBADF)。
    BadDescriptor,
    /// ゲストの番地が途中で途切れている (EFAULT)。
    BadAddress,
    /// 途切れた番地の、ファイルかパイプへの書き込みは確かめていない。
    Unmeasured,
}

/// 写し終えたデータの書き先。`outside` は記述子が指す外の口 (`pwrite` では見ない)、`writes` は書ける記述子か、`short` は頼まれた長さに足りないか。
/// ファイルかパイプへ書けない記述子は、ファイルの層が断る。
///
/// # 契約
/// - 拒む: macOS と同じ順に、書けない外の口、途中で途切れた番地 @test(sake-mac transfer::tests::every_write_goes_where_the_table_says)
/// - 後: 書き先
pub(crate) const fn sink(outside: Option<u32>, offset: Option<i64>, writes: bool, short: bool) -> Result<Sink, Unwritable> {
    if outside.is_some() && !writes {
        return Err(Unwritable::BadDescriptor);
    }
    // (pwrite は、写せた所まで書いてから EFAULT を返す)
    if writes && short && offset.is_none() {
        return Err(if outside.is_some() { Unwritable::BadAddress } else { Unwritable::Unmeasured });
    }
    Ok(match (outside, offset) {
        (Some(crate::calls::ERROR), _) => Sink::Host(Stream::Err),
        (Some(_), _) => Sink::Host(Stream::Out),
        (None, None) => Sink::Here,
        (None, Some(offset)) => Sink::At(offset),
    })
}

/// `lseek` の基点の番号。知らない番号は `None`。
///
/// # 契約
/// - 後: 0 から 4 が、始まり・今の位置・終わり・穴・データ @test(sake-mac transfer::tests::only_five_origins_are_known)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
pub(crate) const fn whence(number: i32) -> Option<Whence> {
    match number {
        0 => Some(Whence::Start),
        1 => Some(Whence::Current),
        2 => Some(Whence::End),
        3 => Some(Whence::Hole),
        4 => Some(Whence::Data),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
