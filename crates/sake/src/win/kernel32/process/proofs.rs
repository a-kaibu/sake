//! GetStartupInfoA・GetStartupInfoW の構造体の形 (`startup_record`)、W 版の名前を足す `append_wide`、
//! IsDebuggerPresent の BOOL (`debugger_presence`) の性質。ゲストのメモリへの書き込みと Windows 実機との照合は
//! guest/modules.c・guest/trialmisc.c の縦断試験。

use super::{DEBUGGER_ATTACHED, STARTF_USESTDHANDLES, STARTUP_INFO_LEN, append_wide, debugger_presence, startup_record};

fn word(bytes: &[u8; 68], index: usize) -> u32 {
    let at = index * 4;
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[kani::proof]
#[kani::unwind(18)]
fn startup_record_layout() {
    let names: (u32, u32) = (kani::any(), kani::any());
    let handles: [u32; 3] = kani::any();
    let bytes = startup_record(names, handles);
    let index: usize = kani::any();
    kani::assume(index < 17);
    let expected = match index {
        0 => STARTUP_INFO_LEN,
        2 => names.0,
        3 => names.1,
        11 => STARTF_USESTDHANDLES,
        14 => handles[0],
        15 => handles[1],
        16 => handles[2],
        _ => 0,
    };
    assert_eq!(word(&bytes, index), expected);
    assert_eq!(STARTUP_INFO_LEN as usize, bytes.len());
}

#[kani::proof]
#[kani::unwind(4)]
fn wide_append_layout() {
    let before: [u8; 2] = kani::any();
    let kept: usize = kani::any();
    kani::assume(kept <= 2);
    let units: [u16; 2] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= 2);
    let mut text = before[..kept].to_vec();
    let Ok(at) = append_wide(&mut text, &units[..count]) else { panic!("短い列は 32 ビットに収まる") };
    // 足す前の長さを返し、元の列は変えず、各単位を LE で並べて 0 の単位で終える。
    assert_eq!(at as usize, kept);
    assert_eq!(text.len(), kept + count * 2 + 2);
    assert_eq!(&text[..kept], &before[..kept]);
    let unit: usize = kani::any();
    kani::assume(unit < count);
    assert_eq!(text[kept + unit * 2], units[unit].to_le_bytes()[0]);
    assert_eq!(text[kept + unit * 2 + 1], units[unit].to_le_bytes()[1]);
    assert_eq!(&text[kept + count * 2..], &[0, 0]);
}

#[kani::proof]
#[kani::unwind(1)]
fn debugger_presence_bool() {
    assert_eq!(debugger_presence(false), 0);
    assert_eq!(debugger_presence(true), 1);
    // sake はデバッガを付けないので、IsDebuggerPresent は FALSE。
    assert_eq!(debugger_presence(DEBUGGER_ATTACHED), 0);
}
