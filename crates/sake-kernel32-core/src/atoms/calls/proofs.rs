//! 名前の写し方の証明 (`copy_plan`)。ゲストのメモリの読み書きは guest/atoms.c と guest/atomsw.c の縦断試験。

use sake_winapi::error::WinError;

use super::Scope;
use super::names::{Plan, copy_plan};
use crate::atoms::NAME_MAX;
use sake_winapi::encoding::Encoding;

/// 全ての表・文字の形・名前の長さ・大きさで、書く文字は入れ物と名前に収まり、終わりの 0 も入れ物に収まる。成功なら書くのは
/// 名前の前からで、足りる大きさなら全て。
#[kani::proof]
#[kani::unwind(1)]
fn atom_copies() {
    let scope = if kani::any() { Scope::Local } else { Scope::Global };
    let form = if kani::any() { Encoding::Ansi } else { Encoding::Wide };
    let len: usize = kani::any();
    kani::assume((1..=NAME_MAX).contains(&len));
    let size: u32 = kani::any();
    let Ok(room) = usize::try_from(size) else { panic!("Kani の機械の usize は 64 ビット") };
    match copy_plan(scope, form, len, size) {
        Plan::Refused(error) => {
            assert!(size <= 1 || size > 0x7FFF_FFFF);
            assert!((error == WinError::MORE_DATA) == (size == 0));
        }
        Plan::Written { kept, ended, whole } => {
            assert!(kept <= len && kept + usize::from(ended) <= room);
            assert!(ended || (scope == Scope::Global && form == Encoding::Wide && kept == room));
            assert!(room <= len || (kept == len && ended && whole));
            assert!(whole || (scope == Scope::Global && form == Encoding::Ansi && room <= len));
        }
    }
}
