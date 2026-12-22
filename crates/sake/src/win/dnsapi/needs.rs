//! dnsapi が他の DLL に頼むこと。dnsapi の処理の関数が自分の状態 ([`super::Dnsapi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

pub(super) use crate::win::kernel32::ctype::upper;
