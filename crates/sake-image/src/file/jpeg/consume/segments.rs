//! JPEG の区切りを読む。

use super::Stop;

/// `data` の `at` から `len` バイト。
///
/// # 契約
/// - 拒む: 届いていなければ `More` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
/// - 後: その範囲 @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
pub(in crate::file::jpeg) fn span(data: &[u8], at: usize, len: usize) -> Result<&[u8], Stop> {
    data.get(at..).and_then(|rest| rest.get(..len)).ok_or(Stop::More)
}

/// `at` の区切りの印の番号。
///
/// # 契約
/// - 拒む: 届いていなければ `More`、印でなければ `Unmeasured` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
pub(in crate::file::jpeg) fn marked(data: &[u8], at: usize) -> Result<u8, Stop> {
    let &[fill, marker] = span(data, at, 2)? else { return Err(Stop::Unmeasured) };
    if fill == 0xff { Ok(marker) } else { Err(Stop::Unmeasured) }
}

/// `at` の印の付いた区切りの中身と、次の区切りの位置。
///
/// # 契約
/// - 拒む: 届いていなければ `More`、長さが 2 未満なら `Unmeasured` @test(sake_image::file::jpeg::consume::tests::a_cut_head_needs_more)
pub(in crate::file::jpeg) fn segment(data: &[u8], at: usize) -> Result<(&[u8], usize), Stop> {
    let &[high, low] = span(data, at.saturating_add(2), 2)? else { return Err(Stop::Unmeasured) };
    let length = usize::from(u16::from_be_bytes([high, low])).checked_sub(2).ok_or(Stop::Unmeasured)?;
    let body = span(data, at.saturating_add(4), length)?;
    Ok((body, at.saturating_add(4).saturating_add(length)))
}
