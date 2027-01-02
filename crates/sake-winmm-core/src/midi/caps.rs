//! MIDIOUTCAPS2 のバイト。

use sake_winapi::encoding::Encoding;

use super::Route;

/// 能力の中身。
struct Device {
    product: u16,
    version: u32,
    name: &'static str,
    technology: u16,
    voices: u16,
    notes: u16,
    support: u32,
}

/// 番号 0 の合成器。
const SYNTH: Device = Device { product: 0x1B, version: 0x100, name: "Microsoft GS Wavetable Synth", technology: 7, voices: 32, notes: 32, support: 1 };

/// MIDI マッパー。
const MAPPER: Device = Device { product: 1, version: 0x500, name: "Microsoft MIDI Mapper", technology: 5, voices: 0, notes: 0, support: 9 };

/// 名前の文字の数。
const NAME: usize = 32;

/// 名前の後の GUID (製造者・製品・名前) のバイトの数。
const GUIDS: usize = 48;

/// 先 `route` の MIDIOUTCAPS2 (`encoding` の形)。
///
/// # 契約
/// - 後: A 版は 100 バイト、W 版は 132 バイト @test(the_caps_have_the_size_of_their_form)
#[must_use]
pub fn bytes(route: Route, encoding: Encoding) -> Vec<u8> {
    let device = match route {
        Route::Device => SYNTH,
        Route::Mapper => MAPPER,
    };
    let mut out = Vec::new();
    // 製造者は Microsoft (MM_MICROSOFT = 1)。
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&device.product.to_le_bytes());
    out.extend_from_slice(&device.version.to_le_bytes());
    for unit in device.name.encode_utf16().chain(core::iter::repeat(0)).take(NAME) {
        match encoding {
            Encoding::Wide => out.extend_from_slice(&unit.to_le_bytes()),
            // 名前は ASCII なので、下のバイトがそのまま文字。
            Encoding::Ansi => out.push(unit.to_le_bytes()[0]),
        }
    }
    out.extend_from_slice(&device.technology.to_le_bytes());
    out.extend_from_slice(&device.voices.to_le_bytes());
    out.extend_from_slice(&device.notes.to_le_bytes());
    out.extend_from_slice(&u16::MAX.to_le_bytes());
    out.extend_from_slice(&device.support.to_le_bytes());
    out.extend(core::iter::repeat_n(0, GUIDS));
    out
}
