//! 再配置の書き込みの試験。

use super::{Address, Outside, write};
use crate::ne::{Coprocessor, Relocation, Source, Target};

#[test]
fn every_site_gets_the_address() {
    let address = Address { selector: 0x1237, offset: 0xFFF0 };
    let made = |source, additive, sites: &[u16]| Relocation { source, target: Target::Coprocessor(Coprocessor::Wait), additive, sites: sites.to_vec() };
    let mut contents = [0x11; 12];
    assert_eq!(write(&mut contents, &made(Source::Far, false, &[6, 1]), address), Ok(()));
    assert_eq!(contents, [0x11, 0xF0, 0xFF, 0x37, 0x12, 0x11, 0xF0, 0xFF, 0x37, 0x12, 0x11, 0x11]);
    // 足し込みの位置の桁あふれは、セレクターへ伝わらない。
    let mut contents = [0x20, 0, 0, 0, 9];
    assert_eq!(write(&mut contents, &made(Source::Far, true, &[0]), address), Ok(()));
    assert_eq!(contents, [0x10, 0, 0x37, 0x12, 9]);
    // 外の場所の前までは書く。
    let mut contents = [0; 3];
    assert_eq!(write(&mut contents, &made(Source::Segment, false, &[0, 2]), address), Err(Outside));
    assert_eq!(contents, [0x37, 0x12, 0]);
    assert_eq!(write(&mut contents, &made(Source::LowByte, false, &[2]), address), Ok(()));
    assert_eq!(contents, [0x37, 0x12, 0xF0]);
}
