//! 再配置の書き込みの Kani の証明。

use super::{Address, Outside, site};
use crate::ne::Source;

/// どの場所・番地・内容でも、欄ごとの和だけが書かれ、他のバイトは変わらず、外なら何も変わらない。
#[kani::proof]
#[kani::unwind(7)]
fn fields_do_not_carry() {
    let before: [u8; 6] = kani::any();
    let mut after = before;
    let (at, selector, offset, additive): (u16, u16, u16, bool) = kani::any();
    let source: Source = kani::any();
    let start = usize::from(at);
    let wrote = site(&mut after, at, source, Address { selector, offset }, additive);
    if start + source.width() > before.len() {
        assert!(wrote == Err(Outside) && after == before);
        return;
    }
    assert!(wrote == Ok(()));
    let probe: usize = kani::any();
    kani::assume(probe < before.len());
    if probe < start || probe >= start + source.width() {
        assert!(after[probe] == before[probe]);
    }
    let read = |bytes: &[u8; 6], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let sum = |at: usize, value: u16| if additive { read(&before, at).wrapping_add(value) } else { value };
    match source {
        Source::LowByte => assert!(after[start] == if additive { before[start].wrapping_add(offset as u8) } else { offset as u8 }),
        Source::Segment => assert!(read(&after, start) == sum(start, selector)),
        Source::Offset => assert!(read(&after, start) == sum(start, offset)),
        Source::Far => assert!(read(&after, start) == sum(start, offset) && read(&after, start + 2) == sum(start + 2, selector)),
    }
}
