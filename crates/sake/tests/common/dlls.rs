//! 試験の DLL の組 (dllbase.dll と、それを import する dllmod.dll)。

use sake::run::Library;
use sake_testkit::{DLLBASE, DLLMOD};

/// 実行ファイル DLL の横に置く二つの DLL。
pub fn both() -> [Library<'static>; 2] {
    [Library { name: "dllbase.dll", bytes: DLLBASE.into() }, Library { name: "dllmod.dll", bytes: DLLMOD.into() }]
}
