//! d3dcompiler_47.dll の export の名前 (guest/exportsd3dc.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3DC_GOLDEN;

/// golden は d3dcompiler_47.dll の一つの DLL の行と、names= の数 (0x1d) の、昇順で重なりの無い名前の行だけを持つ。
#[test]
fn only_d3dcompiler_47_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSD3DC_GOLDEN).map_err(|error| format!("guest/exportsd3dc.golden が UTF-8 でない: {error}"))?;
    let body = text
        .strip_prefix("exportsd3dc: start\r\nd3dcompiler_47.dll functions=0x0000001d names=0x0000001d\r\n")
        .and_then(|rest| rest.strip_suffix("exportsd3dc: end\r\n"))
        .ok_or("d3dcompiler_47.dll だけの形でない")?;
    let names: Vec<&str> = body.lines().collect();
    if names.len() != 0x1d || !names.iter().all(|name| name.starts_with(' ')) || !names.is_sorted_by(|before, after| before < after) {
        return Err(format!("名前が 29 個の昇順の並びでない: {names:?}"));
    }
    Ok(())
}
