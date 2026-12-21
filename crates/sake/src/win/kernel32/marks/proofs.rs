//! SetFileAttributesA が覚える印の種類ごとの決め方。Windows との照合は guest/fileattr.c の縦断試験。

use super::marks_of;
use crate::svc::attributes::{Attributes, Marks};
use crate::win::kernel32::folders::Kind;

/// ファイルはどの立つ所でも残る印を覚え、ディレクトリは TEMPORARY のときだけ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn set_attributes_by_kind() {
    let bits: u32 = kani::any();
    assert_eq!(marks_of(Kind::File, bits), Some(Marks::File(Attributes::set(bits))));
    let directory = marks_of(Kind::Directory, bits);
    if bits & 0x100 != 0 {
        assert_eq!(directory, None);
    } else {
        assert_eq!(directory, Some(Marks::Directory(Attributes::set(bits))));
    }
}
