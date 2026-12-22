//! 後から測った d3d12.dll の export の名前 (guest/exportsd3d12.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3D12_GOLDEN;

/// golden は d3d12.dll の一つの DLL の行と、その names= の数の名前の行だけを持ち、guest/exports.golden の DLL を持たない。
#[test]
fn only_d3d12_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSD3D12_GOLDEN).map_err(|error| format!("guest/exportsd3d12.golden が UTF-8 でない: {error}"))?;
    let lines: Vec<&str> = text.split("\r\n").filter(|line| !line.is_empty()).collect();
    let dlls: Vec<&str> = lines.iter().copied().filter(|line| line.contains(".dll ")).collect();
    if dlls != ["d3d12.dll functions=0x00000013 names=0x00000012"] {
        return Err(format!("DLL の行が d3d12.dll だけでない: {dlls:?}"));
    }
    let names = lines.iter().filter(|line| line.starts_with(' ')).count();
    if names != 0x12 {
        return Err(format!("名前が {names} 個で names= の 18 と合わない"));
    }
    Ok(())
}
