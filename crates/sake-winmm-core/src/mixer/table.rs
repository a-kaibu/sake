//! Windows 実機のミキサーの装置・線・コントロールの表と、ゲストへ書くバイト。

use sake_winapi::encoding::Encoding;
use sake_winapi::word::Word;

use super::{LINE_SOURCE, layout};

/// Windows 実機の MIXERCAPSA。
pub(super) struct Caps {
    /// wMid と wPid。
    pub(super) ids: u32,
    /// vDriverVersion。
    pub(super) version: u32,
    /// szPname (0 を含まない)。
    pub(super) pname: &'static [u8],
    /// fdwSupport。
    pub(super) support: u32,
    /// cDestinations。
    pub(super) destinations: u32,
}

/// Windows 実機の MIXERLINEA と、その線のコントロール。
pub(super) struct Line {
    /// cbStruct から cControls までの 10 語。
    pub(super) words: [u32; 10],
    /// szShortName (0 を含まない)。
    pub(super) short: &'static [u8],
    /// szName (0 を含まない)。
    pub(super) name: &'static [u8],
    /// Target の dwType・dwDeviceID・wMid と wPid・vDriverVersion。
    pub(super) target: [u32; 4],
    /// Target の szPname (0 を含まない)。
    pub(super) pname: &'static [u8],
    /// この線のコントロール。
    pub(super) controls: &'static [Control],
}

/// Windows 実機の MIXERCONTROLA と、その初めの値。
pub(super) struct Control {
    /// cbStruct・dwControlID・dwControlType・fdwControl・cMultipleItems。
    pub(super) words: [u32; 5],
    /// szShortName (0 を含まない)。
    pub(super) short: &'static [u8],
    /// szName (0 を含まない)。
    pub(super) name: &'static [u8],
    /// Bounds の 6 語。
    pub(super) bounds: [u32; 6],
    /// Metrics の 6 語。
    pub(super) metrics: [u32; 6],
    /// 初めの値。
    pub(super) value: u32,
}

include!(concat!(env!("OUT_DIR"), "/mixer_table.rs"));

/// MIXERLINEA の数の欄の位置 (dwDestination・dwSource・dwLineID・fdwLine)。
pub(super) const DESTINATION_AT: usize = 1;
pub(super) const SOURCE_AT: usize = 2;
pub(super) const LINE_ID_AT: usize = 3;
pub(super) const LINE_FLAGS_AT: usize = 4;
/// MIXERCONTROLA の数の欄の位置 (dwControlID・dwControlType)。
pub(super) const CONTROL_ID_AT: usize = 1;
pub(super) const CONTROL_TYPE_AT: usize = 2;
/// Bounds の dwMinimum・dwMaximum の位置。
pub(super) const MINIMUM_AT: usize = 0;
pub(super) const MAXIMUM_AT: usize = 1;

impl Line {
    /// MIXERLINE に書く部分 (位置とバイト)。A 版は名前の 0 の後ろを書かず、W 版は名前の欄を 0 で埋める。
    ///
    /// # 契約
    /// - 後: 32 ビットの A 版は数の欄 (0)、短い名前と 0 (40)、名前と 0 (56)、Target の 4 語 (120)、szPname と 0 (136)。W 版は (40)・(72)・(200)・(216)。x64 では dwUser が 8 バイトで後ろが 4 ずれる @test(prop_a_wide_line_shifts_past_the_user_value) @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests mixerw::the_default_host_matches_windows)
    pub(super) fn parts(&self, width: Word, chars: Encoding) -> Vec<(u32, Vec<u8>)> {
        let [_, destination, source, id, flags, user, component, channels, connections, controls] = self.words;
        let head = [layout::sizes(width).line_of(chars), destination, source, id, flags, user];
        let tail = [component, channels, connections, controls];
        let grown = match width {
            Word::Narrow => 0,
            Word::Wide => 4,
        };
        let mut numbers = bytes(&head);
        numbers.resize(numbers.len().saturating_add(sake_num::host_len(grown)), 0);
        numbers.extend(bytes(&tail));
        let shifted = |at: u32| at.saturating_add(grown);
        let [name, target, pname] = match chars {
            Encoding::Ansi => [56, 120, 136],
            Encoding::Wide => [72, 200, 216],
        };
        let text = |content: &[u8], len: usize| match chars {
            Encoding::Ansi => named(content),
            Encoding::Wide => {
                let mut out = widened(content);
                out.resize(len, 0);
                out
            }
        };
        vec![
            (0, numbers),
            (shifted(40), text(self.short, 32)),
            (shifted(name), text(self.name, 128)),
            (shifted(target), bytes(&self.target)),
            (shifted(pname), text(self.pname, 64)),
        ]
    }
}

impl Control {
    /// MIXERCONTROL に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。W 版は cbStruct と、Bounds の後ろの 4 語、
    /// Metrics の後ろの 5 語も書かない。
    ///
    /// # 契約
    /// - 後: A 版は数の欄 (0)、短い名前と 0 (20)、名前と 0 (36)、Bounds と Metrics (100)。W 版は cbStruct を除く数の欄 (4)、短い名前と 0 (20)、名前と 0 (52)、Bounds の 2 語 (180)、Metrics の 1 語 (204) @test(sake::guests mixer::the_default_host_matches_windows) @test(sake::guests mixerw::the_default_host_matches_windows)
    pub(super) fn parts(&self, chars: Encoding) -> Vec<(u32, Vec<u8>)> {
        match chars {
            Encoding::Ansi => {
                let mut tail = bytes(&self.bounds);
                tail.extend(bytes(&self.metrics));
                vec![(0, bytes(&self.words)), (20, named(self.short)), (36, named(self.name)), (100, tail)]
            }
            Encoding::Wide => {
                let [_, id, kind, flags, items] = self.words;
                let [minimum, maximum, ..] = self.bounds;
                let [steps, ..] = self.metrics;
                let wide = |content: &[u8]| {
                    let mut out = widened(content);
                    out.extend([0, 0]);
                    out
                };
                vec![
                    (4, bytes(&[id, kind, flags, items])),
                    (20, wide(self.short)),
                    (52, wide(self.name)),
                    (180, bytes(&[minimum, maximum])),
                    (204, bytes(&[steps])),
                ]
            }
        }
    }
}

/// ASCII の名前の UTF-16 のバイト (終わりの 0 は含まない)。
fn widened(text: &[u8]) -> Vec<u8> {
    text.iter().flat_map(|&byte| [byte, 0]).collect()
}

/// 語の並びの小さい端のバイト。
///
/// # 契約
/// - 後: 各語の 4 バイトを順に並べたもの @test(sake::guests mixer::the_default_host_matches_windows)
pub(super) fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 名前と終わりの 0。
///
/// # 契約
/// - 後: 名前のバイトと 0 @test(sake::guests mixer::the_default_host_matches_windows)
pub(super) fn named(text: &[u8]) -> Vec<u8> {
    let mut out = text.to_vec();
    out.push(0);
    out
}

/// MIXERCAPSA の 48 バイト (szPname の 0 の後ろは 0)。
///
/// # 契約
/// - 後: wMid と wPid、vDriverVersion、32 バイトの szPname、fdwSupport、cDestinations @test(sake::guests mixer::the_default_host_matches_windows)
pub(super) fn caps_bytes() -> Vec<u8> {
    let caps = &MIXER_CAPS;
    let mut out = bytes(&[caps.ids, caps.version]);
    let mut pname = caps.pname.to_vec();
    pname.resize(32, 0);
    out.extend(pname);
    out.extend(bytes(&[caps.support, caps.destinations]));
    out
}

/// 源の線か (fdwLine に MIXERLINE_LINEF_SOURCE)。
///
/// # 契約
/// - 後: 源の線なら `true`、行き先の線なら `false` @test(sake::guests mixer::the_default_host_matches_windows)
pub(super) const fn is_source(line: &Line) -> bool {
    line.words[LINE_FLAGS_AT] & LINE_SOURCE != 0
}

/// 番号のコントロール。
///
/// # 契約
/// - 後: 表のどれかの線の、dwControlID が `id` のコントロール。無ければ `None` @test(sake::guests mixer::the_default_host_matches_windows)
pub(super) fn control(id: u32) -> Option<&'static Control> {
    MIXER_LINES.iter().flat_map(|line| line.controls).find(|control| control.words[CONTROL_ID_AT] == id)
}
