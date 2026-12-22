//! Windows 実機 (CI の描画装置 Microsoft Basic Render Driver) のアダプターの答えの表と、その引き方。
//!
//! 表は guest/d3d9caps.golden と guest/d3d9init.golden から build/d3d9.rs が作る。表に無い問いは測っていないので `None`。

use super::bits::X8R8G8B8;
use crate::win::d3d::Identifier;
pub(super) use crate::win::d3d::Answer;

/// D3DCAPS9 の語の数。
const CAPS: usize = 76;

/// 装置の種類ごとの GetDeviceCaps。
#[derive(Debug)]
pub(super) struct Caps {
    /// 装置の種類 (D3DDEVTYPE)。
    kind: u32,
    /// 答え。
    pub(super) answer: Answer,
    /// 書いた D3DCAPS9。
    pub(super) words: [u32; CAPS],
}

/// D3DADAPTER_IDENTIFIER9 のバイト数。
pub(super) const IDENTIFIER: usize = 1100;

include!(concat!(env!("OUT_DIR"), "/d3d9_table.rs"));

/// 列 `keys` の中の `key` の番号。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 初めに等しい番号
///
/// 篩型で絞らない: 列はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[K], &K) -> Option<usize>)]
fn place<K: PartialEq>(keys: &[K], key: &K) -> Option<usize> {
    keys.iter().position(|known| known == key)
}

/// 形式 `format` の表示モードの列。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: 番号の順の表示モード
///
/// 篩型で絞らない: 形式はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&[[u32; 4]]>)]
fn modes_of(format: u32) -> Option<&'static [[u32; 4]]> {
    MODES.iter().find(|(known, _)| *known == format).map(|(_, modes)| *modes)
}

/// 形式 `format` の表示モードの数。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: 実機の数 @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) fn mode_count(format: u32) -> Option<u32> {
    u32::try_from(modes_of(format)?.len()).ok()
}

/// 形式 `format` の `index` 番目の D3DDISPLAYMODE。
///
/// # 契約
/// - 拒む: 測っていない形式か、無い番号なら `None`
/// - 後: 幅・高さ・更新の速さ・形式 @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式と番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<&[u32; 4]>)]
pub(super) fn mode(format: u32, index: u32) -> Option<&'static [u32; 4]> {
    modes_of(format)?.get(crate::guest::host_len(index))
}

/// 装置の種類 `kind` の GetDeviceCaps。
///
/// # 契約
/// - 拒む: 測っていない種類なら `None`
/// - 後: 実機の答えと D3DCAPS9 @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&Caps>)]
pub(super) fn adapter_caps(kind: u32) -> Option<&'static Caps> {
    ADAPTER_CAPS.iter().find(|caps| caps.kind == kind)
}

/// 振る舞いの旗 `behavior` で作った HAL の装置の D3DCAPS9。
///
/// # 契約
/// - 拒む: 測っていない旗なら `None`
/// - 後: HAL の D3DCAPS9 の、旗で変わる語を実機の値にしたもの @test(sake::guests d3d9init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<[u32; _]>)]
pub(super) fn device_caps(behavior: u32) -> Option<[u32; CAPS]> {
    let (_, changes) = DEVICE_CAPS.iter().find(|(known, _)| *known == behavior)?;
    let mut words = adapter_caps(1)?.words;
    for (index, value) in *changes {
        *words.get_mut(*index)? = *value;
    }
    Some(words)
}

/// CheckDeviceType。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, u32, bool) -> Option<Answer>)]
pub(super) fn device_type(kind: u32, display: u32, back: u32, windowed: bool) -> Option<Answer> {
    let (_, answers) = TYPES.iter().find(|(key, _)| *key == (kind, display))?;
    let [full, window] = answers.get(place(&DISPLAY_FORMATS, &back)?)?;
    Some(if windowed { *window } else { *full })
}

/// CheckDeviceFormat。`used` は使い道と資源の種類。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, (u32, u32), u32) -> Option<Answer>)]
pub(super) fn device_format(kind: u32, display: u32, used: (u32, u32), format: u32) -> Option<Answer> {
    let (_, answers) = FORMATS.iter().find(|(key, _)| *key == (kind, display, format))?;
    answers.get(place(&USES, &used)?).copied()
}

/// 普通のテクスチャに使える形式か (今の表示の HAL の装置)。
///
/// # 契約
/// - 拒む: 測っていない形式なら `None`
/// - 後: 使い道 0 のテクスチャの CheckDeviceFormat が D3D_OK なら真 @test(sake::guests d3d9init::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
pub(super) fn texture_format(format: u32) -> Option<bool> {
    let [_, _, _, display] = DISPLAY_MODE;
    device_format(1, display, (0, 3), format).map(|answer| answer == Answer::Ok)
}

/// CheckDepthStencilMatch。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答え @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<Answer>)]
pub(super) fn depth_match(kind: u32, display: u32, target: u32, depth: u32) -> Option<Answer> {
    let (_, answers) = DEPTHS.iter().find(|(key, _)| *key == (kind, display, target))?;
    answers.get(place(&DEPTH_FORMATS, &depth)?).copied()
}

/// CheckDeviceMultiSampleType の答えと質の数。
///
/// # 契約
/// - 拒む: 測っていない組なら `None`
/// - 後: 実機の答えと質の数 @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, bool, u32) -> Option<(Answer, u32)>)]
pub(super) fn samples(kind: u32, format: u32, windowed: bool, count: u32) -> Option<(Answer, u32)> {
    let (_, answers) = SAMPLES.iter().find(|(key, _)| *key == (kind, format, windowed))?;
    answers.get(crate::guest::host_len(count)).copied()
}

/// 旗 `flags` の D3DADAPTER_IDENTIFIER9 の全てのバイト。文字列の後ろは 0。
///
/// # 契約
/// - 拒む: 受けない旗なら `None`
/// - 後: 512 バイトの Driver と Description、32 バイトの DeviceName、DriverVersion から後ろの語 @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<[u8; _]>)]
pub(super) fn identifier(flags: u32) -> Option<[u8; IDENTIFIER]> {
    IDENTIFIERS.iter().find(|known| known.flags == flags)?.bytes()
}

/// CheckDeviceFormatConversion の答え。
///
/// # 契約
/// - 拒む: HAL の装置で X8R8G8B8 へ写す、測った元の形式でなければ `None`
/// - 後: 実機の答え @test(sake::guests d3d9caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<Answer>)]
pub(super) fn conversion(kind: u32, source: u32, target: u32) -> Option<Answer> {
    if (kind, target) != (1, X8R8G8B8) {
        return None;
    }
    CONVERSIONS.iter().find(|(format, _)| *format == source).map(|(_, answer)| *answer)
}
