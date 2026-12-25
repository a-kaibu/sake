//! 読む位置の Kani の証明。

use super::Cursor;

/// どのバイト列のどの位置からでも、読み取りは終わりを過ぎず、読めたときだけその大きさだけ進む。
#[kani::proof]
#[kani::unwind(8)]
fn fields_never_pass_the_end() {
    let data: [u8; 6] = kani::any();
    let (len, at): (usize, usize) = kani::any();
    kani::assume(len <= data.len());
    let Some(start) = Cursor::at(&data[..len], at) else {
        assert!(at > len);
        return;
    };
    let left = len - at;
    let after = |size: usize| if left >= size { left - size } else { left };
    let (mut word, mut double) = (start, start);
    assert!((word.word().is_some(), word.rest.len()) == (left >= 2, after(2)));
    assert!((double.double().is_some(), double.rest.len()) == (left >= 4, after(4)));
    let mut counted = start;
    if let Some(text) = counted.counted() {
        assert!(text.len() == usize::from(data[at]));
        assert!(counted.rest.len() + text.len() + 1 == left);
    } else {
        assert!(left == 0 || usize::from(data[at]) > left - 1);
    }
}
