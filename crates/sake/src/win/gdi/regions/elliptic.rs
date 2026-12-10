//! 楕円の領域の走査。
//!
//! 1 から 16 の幅と高さは Windows 実機で測った行ごとの区間をそのまま使う。
//! それより大きい幅と高さは、測っていないので整数の楕円式による近似にする。

/// 測った区間。幅と高さの組ごとに 15 行を下位のバイトから並べ、各バイトは
/// 上位 4 ビットが左端・下位 4 ビットが右端 (排他)。空の行は 0xff。
const MEASURED: [u128; 256] = [
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffffffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff01u128, 0xffffffffffffffffffffffffff0101u128, 0xffffffffffffffffffffffff010101u128,
    0xffffffffffffffffffffff01010101u128, 0xffffffffffffffffffff0101010101u128, 0xffffffffffffffffff010101010101u128, 0xffffffffffffffff01010101010101u128,
    0xffffffffffffff0101010101010101u128, 0xffffffffffff010101010101010101u128, 0xffffffffff01010101010101010101u128, 0xffffffff0101010101010101010101u128,
    0xffffff010101010101010101010101u128, 0xffff01010101010101010101010101u128, 0xff0101010101010101010101010101u128, 0x010101010101010101010101010101u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff02u128, 0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffff02ffu128,
    0xffffffffffffffffffffffff0202ffu128, 0xffffffffffffffffffffff020202ffu128, 0xffffffffffffffffffff02020202ffu128, 0xffffffffffffffffff0202020202ffu128,
    0xffffffffffffffff020202020202ffu128, 0xffffffffffffff02020202020202ffu128, 0xffffffffffffff020202020202ffffu128, 0xffffffffffff02020202020202ffffu128,
    0xffffffffff0202020202020202ffffu128, 0xffffffff020202020202020202ffffu128, 0xffffff02020202020202020202ffffu128, 0xffff0202020202020202020202ffffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff03u128, 0xffffffffffffffffffffffffff1212u128, 0xffffffffffffffffffffffff120312u128,
    0xffffffffffffffffffffff12030312u128, 0xffffffffffffffffffff1203030312u128, 0xffffffffffffffffff121303031312u128, 0xffffffffffffffff12120303031212u128,
    0xffffffffffffff1212030303031212u128, 0xffffffffffff121203030303031212u128, 0xffffffffff12121303030303131212u128, 0xffffffff1212120303030303121212u128,
    0xffffff121212030303030303121212u128, 0xffff12121213030303030313121212u128, 0xff1212121303030303030313121212u128, 0x121212130303030303030313121212u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff04u128, 0xffffffffffffffffffffffffff1313u128, 0xffffffffffffffffffffffff130413u128,
    0xffffffffffffffffffffff13040413u128, 0xffffffffffffffffffffff130413ffu128, 0xffffffffffffffffffff13040413ffu128, 0xffffffffffffffffff1304040413ffu128,
    0xffffffffffffffff131304041313ffu128, 0xffffffffffffff13130404041313ffu128, 0xffffffffffff1313040404041313ffu128, 0xffffffffff131313040404131313ffu128,
    0xffffffff13131304040404131313ffu128, 0xffffff1313130404040404131313ffu128, 0xffff131313130404040413131313ffu128, 0xff13131313040404040413131313ffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff05u128, 0xffffffffffffffffffffffffff1414u128, 0xffffffffffffffffffffffff140514u128,
    0xffffffffffffffffffffff23141423u128, 0xffffffffffffffffffff2314051423u128, 0xffffffffffffffffff231405051423u128, 0xffffffffffffffff23141405141423u128,
    0xffffffffffffff2314140505141423u128, 0xffffffffffff231414050505141423u128, 0xffffffffff23141414050514141423u128, 0xffffffff2314141405050514141423u128,
    0xffffff231414141505051514141423u128, 0xffff23141414140505051414141423u128, 0xff2314141414050505051414141423u128, 0x231414141415050505151414141423u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff06u128, 0xffffffffffffffffffffffffff1515u128, 0xffffffffffffffffffffffff240624u128,
    0xffffffffffffffffffffff24151524u128, 0xffffffffffffffffffff2415061524u128, 0xffffffffffffffffff241506061524u128, 0xffffffffffffffff241515061515ffu128,
    0xffffffffffffffff151506061515ffu128, 0xffffffffffffff15151506151515ffu128, 0xffffffffffff1515150606151515ffu128, 0xffffffffff151515060606151515ffu128,
    0xffffffff24151515060615151524ffu128, 0xffff24151515150606061515151524u128, 0xffff241515151506061515151524ffu128, 0xff24151515150606061515151524ffu128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff07u128, 0xffffffffffffffffffffffffff1616u128, 0xffffffffffffffffffffffff250725u128,
    0xffffffffffffffffffffff25161625u128, 0xffffffffffffffffffff3416071634u128, 0xffffffffffffffffff341607071634u128, 0xffffffffffffffff34161607161634u128,
    0xffffffffffffff3416160707161634u128, 0xffffffffffff341616160716161634u128, 0xffffffffff34161616070716161634u128, 0xffffffff3425161616071616162534u128,
    0xffffff342516161607071616162534u128, 0xffff34251616160707071616162534u128, 0xff3425161616160707161616162534u128, 0x342516161616070707161616162534u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff08u128, 0xffffffffffffffffffffffffff1717u128, 0xffffffffffffffffffffffff260826u128,
    0xffffffffffffffffffffff35171735u128, 0xffffffffffffffffffff3517081735u128, 0xffffffffffffffffff351717171735u128, 0xffffffffffffffff35171708171735u128,
    0xffffffffffffff3517170808171735u128, 0xffffffffffff351717170817171735u128, 0xffffffffffff2617170808171726ffu128, 0xffffffffff261717170817171726ffu128,
    0xffffffff26171717080817171726ffu128, 0xffff35261717170808081717172635u128, 0xff3526171717170808171717172635u128, 0x352617171717080808171717172635u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff09u128, 0xffffffffffffffffffffffffff1717u128, 0xffffffffffffffffffffffff260926u128,
    0xffffffffffffffffffffff36181836u128, 0xffffffffffffffffffff3618091836u128, 0xffffffffffffffffff451818181845u128, 0xffffffffffffffff45181809181845u128,
    0xffffffffffffff4518180909181845u128, 0xffffffffffff451718180918181745u128, 0xffffffffff45271818090918182745u128, 0xffffffff4527181818091818182745u128,
    0xffffff452718181809091818182745u128, 0xffff45271818181809181818182745u128, 0xff4527181818180909181818182745u128, 0x452718181818090909181818182745u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0au128, 0xffffffffffffffffffffffffff2828u128, 0xffffffffffffffffffffffff370a37u128,
    0xffffffffffffffffffffff37191937u128, 0xffffffffffffffffffff46190a1946u128, 0xffffffffffffffffff461919191946u128, 0xffffffffffffffff4619190a191946u128,
    0xffffffffffffff4628191919192846u128, 0xffffffffffff462819190a19192846u128, 0xffffffffff462819190a0a19192846u128, 0xffffffff46281919190a1919192846u128,
    0xffffff45271919190a0a1919192745u128, 0xffff4628191919190a191919192846u128, 0xff4628281919190a0a191919282846u128, 0x462828191919190a19191919282846u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0bu128, 0xffffffffffffffffffffffffff2929u128, 0xffffffffffffffffffffffff380b38u128,
    0xffffffffffffffffffffff471a1a47u128, 0xffffffffffffffffffff471a0b1a47u128, 0xffffffffffffffffff471a1a1a1a47u128, 0xffffffffffffffff46291a0b1a2956u128,
    0xffffffffffffff56291a1a1a1a2956u128, 0xffffffffffff56291a1a0b1a1a2956u128, 0xffffffffff56291a1a0b0b1a1a2956u128, 0xffffffff56281a1a1a0b1a1a1a2856u128,
    0xffffff5638291a1a0b0b1a1a293856u128, 0xffff4729291a1a1a0b1a1a1a292947u128, 0xff5638291a1a1a0b0b1a1a1a293856u128, 0x5638291a1a1a1a0b1a1a1a1a293856u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0cu128, 0xffffffffffffffffffffffffff2a2au128, 0xffffffffffffffffffffffff390c39u128,
    0xffffffffffffffffffffff481b1b48u128, 0xffffffffffffffffffff571b0c1b57u128, 0xffffffffffffffffff572a1b1b2a57u128, 0xffffffffffffffff572a1b0c1b2a57u128,
    0xffffffffffffff572a1b1b1b1b2a57u128, 0xffffffffffff572a1b1b0c1b1b2a57u128, 0xffffffffff572a2a1b1b1b1b2a2a57u128, 0xffffffff57392a1b1b0c1b1b2a3957u128,
    0xffffff57392a1b1b0c0c1b1b2a3957u128, 0xffff57392a1b1b1b0c1b1b1b2a3957u128, 0xff57392a1b1b1b0c0c1b1b1b2a3957u128, 0x57392a2a1b1b1b0c1b1b1b2a2a3957u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0du128, 0xffffffffffffffffffffffffff2b2bu128, 0xffffffffffffffffffffffff490d49u128,
    0xffffffffffffffffffffff491c1c49u128, 0xffffffffffffffffffff581c0d1c58u128, 0xffffffffffffffffff581c0d0d1c58u128, 0xffffffffffffffff582b1c0d1c2b58u128,
    0xffffffffffffff672b1c0d0d1c2b67u128, 0xffffffffffff672b1c1c0d1c1c2b67u128, 0xffffffffff673a1c1c0d0d1c1c3a67u128, 0xffffffff673a2b1c0d0d0d1c2b3a67u128,
    0xffffff673a2b1c1c0d0d1c1c2b3a67u128, 0xffff583a2b1c1c0d0d0d1c1c2b3a58u128, 0xff583a2b1c1c1c0d0d1c1c1c2b3a58u128, 0x583a2b1c1c1c0d0d0d1c1c1c2b3a58u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0eu128, 0xffffffffffffffffffffffffff2c2cu128, 0xffffffffffffffffffffffff4a0e4au128,
    0xffffffffffffffffffffff591d1d59u128, 0xffffffffffffffffffff591d0e1d59u128, 0xffffffffffffffffff681d0e0e1d68u128, 0xffffffffffffffff682c1d0e1d2c68u128,
    0xffffffffffffff682c1d0e0e1d2c68u128, 0xffffffffffff682c1d1d0e1d1d2c68u128, 0xffffffffff683b1d1d0e0e1d1d3b68u128, 0xffffffff683b2c1d0e0e0e1d2c3b68u128,
    0xffffff683b2c1d1d0e0e1d1d2c3b68u128, 0xffff683b2c1d1d0e0e0e1d1d2c3b68u128, 0xff683b2c1d1d1d0e0e1d1d1d2c3b68u128, 0x683b2c2d1d1d0e0e0e1d1d2d2c3b68u128,
    0xffffffffffffffffffffffffffffffu128, 0xffffffffffffffffffffffffffff0fu128, 0xffffffffffffffffffffffffff2d2du128, 0xffffffffffffffffffffffff4b0f4bu128,
    0xffffffffffffffffffffff5a1e1e5au128, 0xffffffffffffffffffff691e0f1e69u128, 0xffffffffffffffffff692d1e1e2d69u128, 0xffffffffffffffff692d1e0f1e2d69u128,
    0xffffffffffffff692d1e0f0f1e2d69u128, 0xffffffffffff692d1e1e0f1e1e2d69u128, 0xffffffffff783c2d1e0f0f1e2d3c78u128, 0xffffffff783c2d1e1e0f1e1e2d3c78u128,
    0xffffff784b2d1e1e0f0f1e1e2d4b78u128, 0xffff693c2d1e1e0f0f0f1e1e2d3c69u128, 0xff694b2d1e1e1e0f0f1e1e1e2d4b69u128, 0x694b2d2d1e1e0f0f0f1e1e2d2d4b69u128,
];

/// 1 行の区間。
pub(crate) type Row = (i64, i64);

/// 測った幅と高さの行。無い行は `None`。
///
/// # 契約
/// - 前: `width` と `height` は 1 から 16
/// - 拒む: なし
/// - 後: `row` の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn measured_row(width: i64, height: i64, row: i64) -> Option<Row> {
    let index = usize::try_from(width.saturating_sub(1).saturating_mul(16).saturating_add(height.saturating_sub(1))).ok()?;
    let packed = *MEASURED.get(index)?;
    let shift = u32::try_from(row).ok()?.checked_mul(8)?;
    let byte = u8::try_from((packed >> shift) & 0xff).unwrap_or(0);
    if byte == 0xff {
        return None;
    }
    Some((i64::from(byte >> 4), i64::from(byte & 0x0f)))
}

/// 床への除算。
///
/// # 契約
/// - 前: `divisor > 0`
/// - 後: `value / divisor` を床へ丸めた値
/// - 変える: なし
/// - 失敗: 何も変えない
fn div_floor(value: i128, divisor: i128) -> i128 {
    let q = value.checked_div(divisor).unwrap_or(0);
    if value.checked_rem(divisor).unwrap_or(0) != 0 && (value < 0) != (divisor < 0) { q.saturating_sub(1) } else { q }
}

/// 天井への除算。
///
/// # 契約
/// - 前: `divisor > 0`
/// - 後: `value / divisor` を天井へ丸めた値
/// - 変える: なし
/// - 失敗: 何も変えない
fn div_ceil(value: i128, divisor: i128) -> i128 {
    div_floor(value.saturating_add(divisor).saturating_sub(1), divisor)
}

/// 測っていない大きさの 1 行を楕円式で近似する。
///
/// # 契約
/// - 前: `width > 0`, `height > 0`, `0 <= row < height - 1`
/// - 拒む: なし
/// - 後: 行の区間。空なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
fn approximate_row(width: i64, height: i64, row: i64) -> Option<Row> {
    let a = i128::from(width.saturating_sub(1));
    let b = i128::from(height.saturating_sub(1));
    if a <= 0 || b <= 0 {
        return None;
    }
    let y2 = i128::from(row).saturating_mul(2).saturating_sub(i128::from(height.saturating_sub(2)));
    let yy = y2.saturating_mul(y2).saturating_mul(a).saturating_mul(a);
    let limit = a.saturating_mul(a).saturating_mul(b).saturating_mul(b);
    if yy > limit {
        return None;
    }
    let mut lo = 0i128;
    let mut hi = a.saturating_add(1);
    while lo < hi {
        let mid = lo.saturating_add(hi.saturating_sub(lo) / 2).saturating_add(1);
        if mid.saturating_mul(mid).saturating_mul(b).saturating_mul(b).saturating_add(yy) <= limit {
            lo = mid;
        } else {
            hi = mid.saturating_sub(1);
        }
    }
    if lo == 0 {
        return None;
    }
    let center = i128::from(width.saturating_sub(2));
    let left = div_ceil(center.saturating_sub(lo), 2).max(0).min(i128::from(width));
    let right = div_floor(center.saturating_add(lo), 2).saturating_add(1);
    let right = right.max(0).min(i128::from(width));
    if right <= left {
        return None;
    }
    Some((i64::try_from(left).unwrap_or(0), i64::try_from(right).unwrap_or(0)))
}

/// 幅と高さの楕円の領域の行。
///
/// # 契約
/// - 前: なし
/// - 後: 行ごとの `(y, 左端, 右端)`。1 から 16 の幅と高さは Windows 実機で測った区間、他は近似。幅か高さが 1 以下なら空
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn rows(width: i64, height: i64) -> Vec<(i64, i64, i64)> {
    if width <= 1 || height <= 1 {
        return Vec::new();
    }
    let measured = (1..=16).contains(&width) && (1..=16).contains(&height);
    let mut out = Vec::new();
    for row in 0..height.saturating_sub(1) {
        let span = if measured { measured_row(width, height, row) } else { approximate_row(width, height, row) };
        if let Some((left, right)) = span {
            out.push((row, left, right));
        }
    }
    out
}
