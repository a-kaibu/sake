//! スレッドごとの記憶域の番号 (kernel32 の `TlsAlloc`・`TlsFree`・`TlsGetValue`・`TlsSetValue`)。
//!
//! Windows と同じく、番号 0 から 63 の値はスレッド環境の TlsSlots (TEB+0xE10) に、64 から 1087 の値は
//! スレッドごとに初めて書くときに取る 1024 個の欄 (TEB+0xF94 の TlsExpansionSlots が指す) に置く。
//! 番号は空いた最も小さいものを渡し、`TlsFree` は全てのスレッドのその番号の値を 0 にする
//! (guest/slots.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::slot_owner::slot_owner;
use sake_kernel32_core::thread::tls::calls::{tls_alloc, tls_free};

/// スレッドごとの記憶域の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "TlsAlloc", pure(slot_owner) tls_alloc),
    api!(Kernel32, "TlsFree", pure(slot_owner) tls_free),
];
