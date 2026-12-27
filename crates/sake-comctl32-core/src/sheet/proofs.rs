//! プロパティシートのページの形と、呼び返しの決まりの証明。

use super::{Duties, Header, acceptable, text_fields};

/// 任意の大きさと旗で、受け取るのは 40 から 4096 と下の 19 ビットの旗だけで、写す文字列の欄は互いに違い、見出しの旗が無ければ初めの版の
/// 大きさ 40 に、あれば 48 に収まること。
#[kani::proof]
#[kani::unwind(7)]
fn sheet_page_shape() {
    let (size, flags): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(acceptable(Header { size, flags }), (40..=4096).contains(&size) && flags >> 19 == 0);
    let fields = text_fields(flags);
    let end = if flags & 0x3000 == 0 { 40 } else { 48 };
    let mut last = 8;
    for at in fields.into_iter().flatten() {
        assert!(at > last && at % 4 == 0 && at + 4 <= end);
        last = at;
    }
    assert_eq!(fields[0].is_some(), flags & 1 == 0);
}

/// 任意の欄で、呼び返しは旗 0x80 と 0 でない番地のときだけ、親の数は旗 0x40 と 0 でない番地のときだけであること。
#[kani::proof]
#[kani::unwind(1)]
fn sheet_page_calls() {
    let duties = Duties { flags: kani::any(), callback: kani::any(), references: kani::any() };
    assert_eq!(duties.call().is_some(), duties.flags & 0x80 != 0 && duties.callback != 0);
    assert_eq!(duties.counted().is_some(), duties.flags & 0x40 != 0 && duties.references != 0);
    assert!(duties.call().is_none_or(|target| target == duties.callback));
    assert!(duties.counted().is_none_or(|count| count == duties.references));
}
