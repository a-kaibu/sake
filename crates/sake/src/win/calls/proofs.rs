//! ゲストの ReadFile から呼ぶ、終端時の転送内容の範囲。

use super::completed_read_prefix;
use crate::end::{Broken, End};

#[kani::proof]
#[kani::unwind(1)]
fn file_read_completion_selects_only_reported_prefix() {
    let payload: [u8; 32] = kani::any();
    let bytes: usize = kani::any();
    let done: u32 = kani::any();
    let failed: bool = kani::any();
    kani::assume(bytes <= payload.len());
    let input = &payload[..bytes];
    let result = completed_read_prefix(input, done, failed);
    if failed {
        assert!(matches!(result, Ok(None)));
    } else if u64::from(done) > u64::try_from(bytes).unwrap() {
        assert!(matches!(result, Err(End::Broken(Broken::State(_)))));
    } else {
        let prefix = result.unwrap().unwrap();
        assert_eq!(u64::try_from(prefix.len()).unwrap(), u64::from(done));
        assert_eq!(prefix.as_ptr(), input.as_ptr());
    }
}
