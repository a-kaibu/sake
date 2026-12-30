//! Windows 実機のミキサーの装置・線・コントロールの表と、ゲストへ書くバイト。

use super::LINE_SOURCE;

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
    /// MIXERLINEA に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。
    ///
    /// # 契約
    /// - 後: 数の欄 (0)、短い名前と 0 (40)、名前と 0 (56)、Target の 4 語 (120)、szPname と 0 (136) @test(sake::guests mixer::the_default_host_matches_windows)
    pub(super) fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        vec![(0, bytes(&self.words)), (40, named(self.short)), (56, named(self.name)), (120, bytes(&self.target)), (136, named(self.pname))]
    }
}

impl Control {
    /// MIXERCONTROLA に書く部分 (位置とバイト)。名前の 0 の後ろは書かない。
    ///
    /// # 契約
    /// - 後: 数の欄 (0)、短い名前と 0 (20)、名前と 0 (36)、Bounds と Metrics (100) @test(sake::guests mixer::the_default_host_matches_windows)
    pub(super) fn parts(&self) -> Vec<(u32, Vec<u8>)> {
        let mut tail = bytes(&self.bounds);
        tail.extend(bytes(&self.metrics));
        vec![(0, bytes(&self.words)), (20, named(self.short)), (36, named(self.name)), (100, tail)]
    }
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
