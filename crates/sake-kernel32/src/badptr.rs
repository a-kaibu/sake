//! 番地を確かめる関数の行 ([`sake_kernel32_core::badptr`])。

use sake::win::api::{Api, api};
use sake_kernel32_core::badptr::{is_bad_code_ptr, is_bad_read_ptr, is_bad_string_ptr_a, is_bad_string_ptr_w, is_bad_write_ptr};

use crate::memory_of as memory;

/// 番地を確かめる関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "IsBadCodePtr", narrow pure(memory) is_bad_code_ptr),
    api!(Kernel32, "IsBadReadPtr", narrow pure(memory) is_bad_read_ptr),
    api!(Kernel32, "IsBadStringPtrA", narrow pure(memory) is_bad_string_ptr_a),
    api!(Kernel32, "IsBadStringPtrW", narrow pure(memory) is_bad_string_ptr_w),
    api!(Kernel32, "IsBadWritePtr", narrow pure(memory) is_bad_write_ptr),
];
