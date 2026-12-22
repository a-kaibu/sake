//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) の Direct3D 8 のアダプターの答えの表と、その引き方。
//!
//! 表は guest/d3d8caps.golden と guest/d3d8init.golden から build/d3d8.rs が作る。表に無い問いは測っていないので `None`。

use crate::guest::host_len;
use crate::win::d3d::{Answer, Identifier};

/// D3DCAPS8 の語の数。
const CAPS: usize = 53;

/// 装置の種類ごとの GetDeviceCaps。
#[derive(Debug)]
pub(super) struct Caps {
    /// 装置の種類 (D3DDEVTYPE)。
    kind: u32,
    /// 答え。
    pub(super) answer: Answer,
    /// 書いた D3DCAPS8。
    pub(super) words: [u32; CAPS],
}

/// D3DADAPTER_IDENTIFIER8 のバイト数。
pub(super) const IDENTIFIER: usize = 1068;

include!(concat!(env!("OUT_DIR"), "/d3d8_table.rs"));

/// X8R8G8B8 と、その後に同じ順で並ぶ R5G6B5。
const MODE_FORMATS: [u32; 2] = [22, 23];

/// EnumAdapterModes の番号の全ての数。
///
/// # 契約
/// - 後: X8R8G8B8 と R5G6B5 の表示モードの数の和 @test(sake::guests d3d8caps::the_default_host_matches_windows)
#[flux_rs::spec(fn() -> u32)]
pub(super) fn mode_count() -> u32 {
    MODES.iter().map(|_| 2).sum()
}

/// `index` 番目の D3DDISPLAYMODE。
///
/// # 契約
/// - 拒む: 無い番号なら `None`
/// - 後: 幅・高さ・更新の速さ・形式 (X8R8G8B8 の全ての後に、同じ大きさの R5G6B5) @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<[u32; 4]>)]
pub(super) fn mode(index: u32) -> Option<[u32; 4]> {
    let index = host_len(index);
    let (format, mode) = match (MODES.get(index), index.checked_sub(MODES.len())) {
        (Some(mode), _) => (MODE_FORMATS[0], mode),
        (None, Some(rest)) => (MODE_FORMATS[1], MODES.get(rest)?),
        (None, None) => return None,
    };
    let [width, height, rate] = *mode;
    Some([width, height, rate, format])
}

/// 装置の種類 `kind` の GetDeviceCaps。
///
/// # 契約
/// - 拒む: 測っていない種類なら `None`
/// - 後: 実機の答えと D3DCAPS8 @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&Caps>)]
pub(super) fn adapter_caps(kind: u32) -> Option<&'static Caps> {
    ADAPTER_CAPS.iter().find(|caps| caps.kind == kind)
}

/// 種類 `kind`、振る舞いの旗 `behavior` で作った装置の D3DCAPS8。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 装置の種類の D3DCAPS8 の、旗で変わる語を実機の値にしたもの @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<[u32; CAPS]>)]
pub(super) fn device_caps(kind: u32, behavior: u32) -> Option<[u32; CAPS]> {
    let (_, changes) = DEVICE_CAPS.iter().find(|(known, _)| *known == behavior)?;
    let mut words = adapter_caps(kind)?.words;
    for (index, value) in *changes {
        *words.get_mut(*index)? = *value;
    }
    Some(words)
}

/// CheckDeviceType。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, u32, bool) -> Option<Answer>)]
pub(super) fn device_type(kind: u32, display: u32, back: u32, windowed: bool) -> Option<Answer> {
    let column = DISPLAY_FORMATS.iter().position(|format| *format == back)?;
    let (_, answers) = TYPES.iter().find(|(key, _)| *key == (kind, display))?;
    answers.get(column)?.get(usize::from(windowed)).copied()
}

/// CheckDeviceFormat。`used` は使い道と資源の種類。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, (u32, u32), u32) -> Option<Answer>)]
pub(super) fn device_format(kind: u32, display: u32, used: (u32, u32), format: u32) -> Option<Answer> {
    let column = USES.iter().position(|known| *known == used)?;
    let (_, answers) = FORMATS.iter().find(|(key, _)| *key == (kind, display, format))?;
    answers.get(column).copied()
}

/// 今の表示の HAL の装置が、使い道と資源の種類 `used` の形式 `format` を作れるか。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: CheckDeviceFormat が D3D_OK なら真 @test(sake::guests d3d8init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn((u32, u32), u32) -> Option<bool>)]
pub(super) fn creatable(used: (u32, u32), format: u32) -> Option<bool> {
    let [_, _, _, display] = DISPLAY_MODE;
    Some(device_format(1, display, used, format)? == Answer::Ok)
}

/// CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<Answer>)]
pub(super) fn depth_match(kind: u32, display: u32, target: u32, depth: u32) -> Option<Answer> {
    let column = DEPTH_FORMATS.iter().position(|format| *format == depth)?;
    let (_, answers) = DEPTHS.iter().find(|(key, _)| *key == (kind, display, target))?;
    answers.get(column).copied()
}

/// CheckDeviceMultiSampleType。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, bool, u32) -> Option<Answer>)]
pub(super) fn samples(kind: u32, format: u32, windowed: bool, count: u32) -> Option<Answer> {
    let (_, answers) = SAMPLES.iter().find(|(key, _)| *key == (kind, format, u32::from(windowed)))?;
    answers.get(host_len(count)).copied()
}

/// 旗 `flags` の D3DADAPTER_IDENTIFIER8 の全てのバイト。
///
/// # 契約
/// - 拒む: 受けない旗なら `None`
/// - 後: 512 バイトの Driver と Description、DriverVersion から後ろの語 @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<[u8; IDENTIFIER]>)]
pub(super) fn identifier(flags: u32) -> Option<[u8; IDENTIFIER]> {
    IDENTIFIERS.iter().find(|known| known.flags == flags)?.bytes()
}
