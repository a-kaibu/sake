//! BSTR の表の行。処理と決まりは [`sake_oleaut32_core::bstr::calls`]。

use sake::win::api::{Api, api};
use sake_oleaut32_core::bstr::calls::{
    SysAllocString, SysAllocStringByteLen, SysAllocStringLen, SysFreeString, SysReAllocString, SysReAllocStringLen,
    sys_string_byte_len, sys_string_len,
};

use crate::needs::guest;

/// BSTR の関数。
pub static APIS: [Api; 8] = [
    api!(Oleaut32, "SysAllocString", step(guest) SysAllocString),
    api!(Oleaut32, "SysAllocStringByteLen", step(guest) SysAllocStringByteLen),
    api!(Oleaut32, "SysAllocStringLen", step(guest) SysAllocStringLen),
    api!(Oleaut32, "SysFreeString", step(guest) SysFreeString),
    api!(Oleaut32, "SysReAllocString", narrow step(guest) SysReAllocString),
    api!(Oleaut32, "SysReAllocStringLen", narrow step(guest) SysReAllocStringLen),
    api!(Oleaut32, "SysStringByteLen", pure(guest) sys_string_byte_len),
    api!(Oleaut32, "SysStringLen", pure(guest) sys_string_len),
];
