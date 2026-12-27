//! LZW の圧縮の行。

use super::*;

/// 一行ずつ読む読み手。
pub(super) struct Lines<'a> {
    /// まだ渡していない小さい塊の並び。
    pub(super) blocks: &'a [u8],
    /// 今の小さい塊の、展開していないバイト。
    pub(super) held: &'a [u8],
    pub(super) lzw: Decoder,
    /// 小さい塊の長さがデータの残りより大きい所まで読んだ。
    pub(super) cut: bool,
}

/// 絵の画素の行。
///
/// # 契約
/// - 拒む: 符号の長さが 8 を超えれば `Memory`、行が揃う前に表に無い符号があれば `Pixels` @test(broken_animations_answer_as_windows) @test(codes_outside_the_table_are_refused)
/// - 後: 組み込んだ順の絵は上からの順に戻した行。小さい塊が尽きた後の画素は 0。符号の長さが 1 なら全て `ground` @test(animations_match_the_measured_rules)
/// - 後: 行が揃う前に長さの足りない小さい塊に届けば、読んだ行は組み込む順で一つ後の行に入る @test(sake::guests wicgifcut::the_default_host_matches_windows)
pub(super) fn rows(data: &[u8], least: u8, size: Size, laced: bool, ground: u8) -> Result<Rows, Fault> {
    let len = usize::from(u16::try_from(size.width).map_err(|_| Fault::Pixels)?);
    if least > 8 {
        return Err(Fault::Memory);
    }
    let mut rows = Rows::new(vec![if least == 1 { ground } else { 0 }; len]);
    if len == 0 {
        return Ok(rows);
    }
    let mut order = Vec::new();
    if laced {
        for (start, step) in LACED {
            order.extend((start..size.height).step_by(step));
        }
    } else {
        order.extend(0..size.height);
    }
    let mut lines = Lines::new(data, least);
    let mut read = Vec::new();
    for _ in &order {
        let mut row = vec![0; len];
        let more = lines.next(&mut row)?;
        if least != 1 {
            read.push(row);
        }
        if !more {
            // データが尽きた後の行は全て 0。
            break;
        }
    }
    // 小さい塊がファイルの終わりで切れれば、読んだ行は組み込む順で一つ後の行に入り、初めの行は 0 で、最後の行の次に当たる行は無くなる。
    for (y, row) in order.into_iter().skip(usize::from(lines.cut)).zip(read) {
        rows.put(y, row);
    }
    Ok(rows)
}
