//! GetStartupInfoA・GetStartupInfoW の構造体の形、W 版の名前を足す所、GetModuleFileNameA・W が書くパスのバイトの性質。
//! ゲストのメモリへの書き込みと Windows 実機との照合は guest/modules.c の縦断試験。

use sake_winapi::encoding::Encoding;
use super::{Startup, append_wide, module_path, startup_record};

fn word(bytes: &[u8; 68], index: usize) -> u32 {
    let at = index * 4;
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// 範囲: startup_record の任意の欄の値。17 語の各欄。
#[kani::proof]
#[kani::unwind(18)]
fn startup_record_layout() {
    let startup = Startup { desktop: kani::any(), title: kani::any(), input: kani::any(), output: kani::any(), error: kani::any(), flags: kani::any(), show: kani::any() };
    let bytes = startup_record(startup);
    let index: usize = kani::any();
    kani::assume(index < 17);
    let expected = match index {
        0 => 68,
        2 => startup.desktop,
        3 => startup.title,
        11 => startup.flags,
        12 => u32::from(startup.show),
        14 => startup.input,
        15 => startup.output,
        16 => startup.error,
        _ => 0,
    };
    assert_eq!(word(&bytes, index), expected);
}

/// 範囲: append_wide の 0..2 バイトの前の列と 0..2 単位の UTF-16。位置・LE の並び・終端。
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
    let Some(at) = append_wide(&mut text, units.into_iter().take(count)) else { panic!("短い列は 32 ビットに収まる") };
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

/// GetModuleFileNameA・W が書くバイト: 切り詰めと終わりの 0 と文字の幅。
#[kani::proof]
#[kani::unwind(10)]
fn module_path_written() {
    let path: [u16; 3] = kani::any();
    let size: u32 = kani::any();
    kani::assume(size <= 4);
    let kept = if size > 3 { 3 } else { size.saturating_sub(1) as usize };
    let Some(ansi) = module_path(&path, Encoding::Ansi, size) else { panic!("短いパス") };
    assert_eq!(ansi.length, if size > 3 { Some(3) } else { None });
    assert_eq!(ansi.bytes.len(), kept + 1);
    assert_eq!(ansi.bytes.last(), Some(&0));
    let Some(wide) = module_path(&path, Encoding::Wide, size) else { panic!("短いパス") };
    assert_eq!(wide.bytes.len(), (kept + 1) * 2);
    assert_eq!(wide.bytes.get(kept * 2..), Some(&[0u8, 0][..]));
    if kept > 0 {
        assert_eq!(wide.bytes.first().copied(), Some(path[0].to_le_bytes()[0]));
        assert_eq!(ansi.bytes.first().copied(), Some(path[0].to_le_bytes()[0]));
    }
}
