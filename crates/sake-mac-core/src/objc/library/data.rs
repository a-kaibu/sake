//! libobjc のデータの頁の中身。

use super::{Named, CACHE, META, NAMES, OBJECT};
use crate::libsystem::PAGE;

/// データの頁: `NSObject` のクラスの構造体と、セレクタの名前。
pub(super) fn data(base: u64) -> (Vec<u8>, Vec<(Named, u64)>) {
    let at = |offset: usize| base.wrapping_add(sake_num::len64(PAGE)).wrapping_add(sake_num::len64(offset));
    let mut data = Vec::new();
    // クラス: isa はメタクラス、上は無し。メタクラス: isa は自分、上はクラス
    for (isa, superclass) in [(at(META), 0), (at(META), at(OBJECT))] {
        for word in [isa, superclass, at(CACHE), 0, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
    }
    data.resize(NAMES, 0);
    let mut selectors = Vec::new();
    for named in Named::ALL {
        selectors.push((named, at(data.len())));
        data.extend_from_slice(named.name());
        data.push(0);
    }
    (data, selectors)
}
