//! 読み込みの旗・名前の形・放す数の性質。

use super::naming::system32_shaped;
use super::releasing::after_release;
use super::routes::{First, FreshError, LOAD_LIBRARY_SEARCH_SYSTEM32, first_load, full_name_fresh, measured_flags};
use crate::error::WinError;

/// `bytes` の初めの任意の長さの名前 (UTF-8 でなければ無し)。
fn short_name<const N: usize>(bytes: &[u8; N]) -> Option<&str> {
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    core::str::from_utf8(&bytes[..len]).ok()
}

/// 旗は 0 と 0x800 だけを受け取り、8 バイトまでの行き先の名前は combase・comctl32・d2d1・d3d11・dwmapi・dwrite・user32・uxtheme・wintrust だけが初めての読み込みで最後のエラーを変える。
#[kani::proof]
#[kani::unwind(10)]
fn load_ex_routes() {
    let flags: u32 = kani::any();
    assert_eq!(measured_flags(flags), flags == 0 || flags == LOAD_LIBRARY_SEARCH_SYSTEM32);
    let bytes: [u8; 8] = kani::any();
    let Some(target) = short_name(&bytes) else { return };
    let first = first_load(target);
    assert_eq!(first == First::Set(WinError::FILE_NOT_FOUND), matches!(target, "combase" | "dwmapi"));
    assert_eq!(first == First::Set(WinError::SXS_KEY_NOT_FOUND), target == "user32");
    assert_eq!(first == First::Set(WinError::SUCCESS), matches!(target, "d2d1" | "d3d11" | "uxtheme" | "wintrust"));
    assert_eq!(first == First::Set(WinError::MOD_NOT_FOUND), target == "comctl32");
    assert_eq!(first == First::Set(WinError::INSUFFICIENT_BUFFER), target == "dwrite");
    assert!(first == First::Keep || matches!(target, "combase" | "comctl32" | "d2d1" | "d3d11" | "dwmapi" | "dwrite" | "user32" | "uxtheme" | "wintrust"));
}

/// `C:\Windows\system32\` (区切りと大文字と小文字はどれでも) に区切りの無い 2 バイトの名前を足した形だけが真、名前に区切りが
/// あるか前の部分の一文字が違えば偽。
#[kani::proof]
#[kani::unwind(24)]
fn system32_file_names() {
    let mut text = *b"C:\\Windows\\system32\\ab";
    let name: [u8; 2] = kani::any();
    text[20..].copy_from_slice(&name);
    if kani::any() {
        text[2] = b'/';
        text[1] = b':';
        text[3] = b'w';
    }
    let position: usize = kani::any();
    kani::assume(position < 20);
    let spoil: bool = kani::any();
    let original = text[position];
    if spoil {
        text[position] = b'#';
    }
    let separated = name.iter().any(|byte| matches!(byte, b'\\' | b'/'));
    let spoiled = spoil && original != b'#';
    assert_eq!(system32_shaped(&text), !(separated || spoiled));
}

/// 放せるのは、数が残るか import に書かれた DLL だけ。数は一つ減り、0 より下がらない。
#[kani::proof]
#[kani::unwind(1)]
fn release_counts_down() {
    let (loads, imported): (u32, bool) = (kani::any(), kani::any());
    match after_release(loads, imported) {
        None => assert!(loads == 0 && !imported),
        Some(left) => assert!((loads != 0 || imported) && left == if loads == 0 { 0 } else { loads - 1 }),
    }
}

/// 完全な名前で初めて読み込むときの最後のエラーは、sfc と version と usp10 は変えず、user32 は ERROR_SXS_KEY_NOT_FOUND、他の 7 バイトまでの名前は
/// 測っていない。
#[kani::proof]
#[kani::unwind(10)]
fn full_name_fresh_errors() {
    assert_eq!(full_name_fresh("version"), FreshError::Kept);
    assert_eq!(full_name_fresh("usp10"), FreshError::Kept);
    assert_eq!(full_name_fresh("sfc"), FreshError::Kept);
    assert_eq!(full_name_fresh("user32"), FreshError::Set(WinError::SXS_KEY_NOT_FOUND));
    let bytes: [u8; 7] = kani::any();
    let Some(stem) = short_name(&bytes) else { return };
    let got = full_name_fresh(stem);
    if stem != "version" && stem != "usp10" && stem != "sfc" && stem != "user32" {
        assert_eq!(got, FreshError::Unmeasured);
    }
}
