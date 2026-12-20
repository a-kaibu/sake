//! GDI 実装の Kani ハーネス。API 全体でなく、対象関数と入力範囲は docs/proofs.tsv。

/// kikizake GDI.ROP3.TRUTH。任意のビット位置に他のビットが影響しないことも調べる。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_rop3_bit() {
    let code: u8 = kani::any();
    let (p, s, d): (u32, u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(p) << 2) | (bit(s) << 1) | bit(d);
    assert_eq!(bit(super::surface::rop3(code, p, s, d)), u32::from(code >> index) & 1);
}

/// kikizake GDI.ROP2.TRUTH と GDI.ROP2.ZERO。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rop2_bit() {
    let mode: u32 = kani::any();
    kani::assume(mode <= 16);
    let (p, d): (u32, u32) = kani::any();
    let i = kani::any::<u32>() & 31;
    let bit = |v: u32| (v >> i) & 1;
    let index = (bit(p) << 1) | bit(d);
    assert_eq!(bit(super::draw::rop2(mode, p, d)), (mode.wrapping_sub(1) >> index) & 1);
}

/// GDI.RGN.RECT。端点の小さい方だけを含むという仕様を、方向別に書く。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_rect_membership() {
    let [l, t, r, b, x, y]: [i32; 6] = kani::any();
    let rect = super::regions::ordered_box([l, t, r, b]);
    let horizontal = (l <= x && x < r) || (r <= x && x < l);
    let vertical = (t <= y && y < b) || (b <= y && y < t);
    assert_eq!(rect.contains(i64::from(x), i64::from(y)), horizontal && vertical);
    assert_eq!(rect.is_empty(), l == r || t == b);
}

/// 有効な深さの必要十分条件を、符号つきの広い整数で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_restore_index() {
    let depth: usize = kani::any();
    let level: i32 = kani::any();
    let n = i128::from(level);
    let len = i128::try_from(depth).unwrap();
    let wanted = if n > 0 { n - 1 } else { len + n };
    let index = super::dc::restore_index(depth, level);
    assert_eq!(index.is_some(), wanted >= 0 && wanted < len);
    if let Some(i) = index {
        assert_eq!(i128::try_from(i).unwrap(), wanted);
    }
}

/// CreateBitmap・SetBitmapBits の白黒の行の幅: 偶数バイトで、幅のビットを収める最小の 16 ビットの倍数。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_mono_stride() {
    let width: u32 = kani::any();
    kani::assume(width <= u32::MAX - 15);
    let stride = u64::from(super::device::mono_stride(width));
    let bits = u64::from(width);
    assert_eq!(stride % 2, 0);
    assert!(stride * 8 >= bits);
    assert!(stride * 8 < bits + 16);
}

/// TextOutA の長さの道: 負の長さ・既定のフォントの長さ 0・それ以外を、全ての u32 の長さで分ける。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_length() {
    use super::text::draw::{TextLength, text_length};
    let len: u32 = kani::any();
    let stock: bool = kani::any();
    let wanted = if len > 0x7FFF_FFFF {
        TextLength::Negative
    } else if len == 0 && stock {
        TextLength::Skip
    } else {
        TextLength::Draw
    };
    assert_eq!(text_length(len, stock), wanted);
}
