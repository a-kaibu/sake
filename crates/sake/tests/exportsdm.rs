//! 後から測った、関数を作らないシステムの DLL の export の名前 (guest/exportsdm.golden) の形を確かめる。

use sake_testkit::EXPORTSDM_GOLDEN;

/// golden は 4 つの DLL の行と、それぞれの names= の数の名前の行だけを持つ。
#[test]
fn the_four_dlls_are_listed_with_their_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSDM_GOLDEN).map_err(|error| format!("guest/exportsdm.golden が UTF-8 でない: {error}"))?;
    let mut counted: Vec<(&str, usize)> = Vec::new();
    for line in text.split("\r\n").filter(|line| line.contains(" names=") || line.starts_with(' ')) {
        match (line.strip_prefix(' '), counted.last_mut()) {
            (Some(_), Some((_, names))) => *names = names.saturating_add(1),
            (Some(name), None) => return Err(format!("名前 {name} が DLL の行より前にある")),
            (None, _) => counted.push((line, 0)),
        }
    }
    let wanted = [
        ("msdmo.dll functions=0x0000000f names=0x0000000f", 15),
        ("ksuser.dll functions=0x00000008 names=0x00000008", 8),
        ("ksproxy.ax functions=0x0000000a names=0x0000000a", 10),
        ("olepro32.dll functions=0x0000000b names=0x0000000b", 11),
    ];
    if counted == wanted { Ok(()) } else { Err(format!("DLL の行か名前の数が違う: {counted:?}")) }
}
