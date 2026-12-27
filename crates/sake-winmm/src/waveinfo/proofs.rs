//! waveOut の装置の番号・説明の大きさ・メッセージの性質。Windows 実機との照合は guest/waveinfo.c の縦断試験。

use super::{Named, Route, Wish};
use super::messages::{Told, told};
use sake_kernel32::folders::Chars;

/// 番号の先は 0 と WAVE_MAPPER だけで、先の番号から同じ先へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn wave_routes() {
    let id: u32 = kani::any();
    match Route::of(id) {
        Some(route) => assert_eq!(route.id(), id),
        None => assert!(id != 0 && id != u32::MAX),
    }
    let route: Route = kani::any();
    assert_eq!(Route::of(route.id()), Some(route));
}

/// 写す大きさは求めた大きさで、構造体を越えない。W 版は構造体の大きさのときだけ写す。
#[kani::proof]
#[kani::unwind(1)]
fn wave_caps_sizes() {
    let (size, caps): (u32, u32) = (kani::any(), kani::any());
    let (chars, len) = if kani::any() { (Chars::Ansi, 52) } else { (Chars::Wide, 84) };
    match Wish::of(chars, size, caps) {
        Wish::Nothing => assert_eq!(size, 0),
        Wish::NoRoom => assert!(size != 0 && caps == 0),
        Wish::Copy(keep) => assert!(caps != 0 && keep == size && size != 0 && if len == 52 { size <= len } else { size == len }),
        Wish::Short => assert!(caps != 0 && len == 84 && size != 0 && size < len),
        Wish::Long => assert!(caps != 0 && size > len),
    }
}

/// ゲストのメモリへ書くのは、音量なら HWAVEOUT、装置の道筋の大きさなら装置の番号のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn wave_messages() {
    let route: Route = kani::any();
    let named = if kani::any() { Named::Route(route) } else { Named::Handle(route) };
    let message: u32 = kani::any();
    match told(named, message) {
        Some(Told::Volume) => assert!(message == 0x10 && named == Named::Handle(route)),
        Some(Told::NameLen) => assert!(message == 0x80D && named == Named::Route(Route::Device)),
        Some(Told::Value(value)) => assert!(matches!(value, 6 | 8) || (message == 3 && value == if named == Named::Handle(Route::Mapper) { 1 } else { 0x6_0000 })),
        None => assert!(matches!(named, Named::Route(Route::Mapper) | Named::Handle(Route::Mapper)) || !matches!(message, 0 | 3 | 4 | 5 | 0x10 | 0x15 | 0x17 | 0x815 | 0x4000 | 0xFFFF)),
    }
}
