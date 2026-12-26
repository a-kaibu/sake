//! ID3D11Device1::CreateDeviceContextState の引数の確かめと、状態の物の中身。

use sake_save::Save;

use crate::pipeline::Pipeline;

/// D3D11_SDK_VERSION。
const SDK_VERSION: u32 = 7;
/// D3D11_1_CREATE_DEVICE_CONTEXT_STATE_SINGLETHREADED。
const SINGLE_THREADED: u32 = 1;
/// Windows の知る機能の段。12_2 (0xc200) は知らない段として断る。
const KNOWN: [u32; 9] = [0x9100, 0x9200, 0x9300, 0xA000, 0xA100, 0xB000, 0xB100, 0xC000, 0xC100];
/// ID3D10Device・ID3D10Device1 の形の状態が持てる最も高い段。
const TEN_HIGHEST: u32 = 0xA100;

/// 読む段の数の上限。
const MOST_LEVELS: u32 = 4096;

/// 段の数が `many` の並びを読むバイト数。
///
/// # 契約
/// - 後: 4096 段までの 4 バイトずつ @test(tests::the_listed_levels_are_read_four_bytes_each)
///
/// 篩型で絞らない: ゲストの引数はどの値でも (上限で止める)
#[must_use]
pub const fn listed_bytes(many: u32) -> u32 {
    let many = if many < MOST_LEVELS { many } else { MOST_LEVELS };
    many.saturating_mul(4)
}

/// 状態の物が真似る装置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emulated {
    /// ID3D11Device・ID3D11Device1。
    Eleven,
    /// ID3D10Device・ID3D10Device1。
    Ten,
}

/// 作る引数。
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// D3D11_1_CREATE_DEVICE_CONTEXT_STATE_FLAG。
    pub flags: u32,
    /// SDK の版。
    pub sdk: u32,
    /// 望む段の並び。
    pub levels: &'a [u32],
    /// 真似る装置。
    pub emulated: Emulated,
}

impl Asked<'_> {
    /// 状態を作る段。一つのスレッドの装置は `single_threaded`。
    ///
    /// # 契約
    /// - 拒む: 版が 7 でない、旗が 1 の外を持つ、旗の有無が装置と違う、選べる段より前に知らない段がある、選べる段が無いなら None (呼び出しは E_INVALIDARG)
    /// - 後: 並びの初めから見て、真似る装置が持てる最初の段 @test(tests::the_first_level_the_interface_holds_is_chosen) @test(sake::guests d3d11ctxstate::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの引数はどの値でも (断るだけ)
    #[must_use]
    pub fn chosen(self, single_threaded: bool) -> Option<u32> {
        let flagged = self.flags & SINGLE_THREADED != 0;
        if self.sdk != SDK_VERSION || self.flags > SINGLE_THREADED || flagged != single_threaded {
            return None;
        }
        let highest = match self.emulated {
            Emulated::Eleven => u32::MAX,
            Emulated::Ten => TEN_HIGHEST,
        };
        for level in self.levels {
            if !KNOWN.contains(level) {
                return None;
            }
            if *level <= highest {
                return Some(*level);
            }
        }
        None
    }
}

/// 状態の物 (ID3DDeviceContextState) の中身。
#[derive(Debug, Save)]
pub struct Stored<I: Ord> {
    /// 状態の段。文脈に入れている間、装置の GetFeatureLevel はこれを返す。
    #[save(1)]
    pub level: u32,
    /// 文脈に入れていない間の状態。文脈に入れている間は初めのもの。
    #[save(2)]
    pub pipeline: Pipeline<I>,
    /// ID3D10Device の形の状態か。入っている間は D3D10 の面の呼び出しが効き、D3D11 の文脈の呼び出しは効かない。
    #[save(3, absent = false)]
    pub ten: bool,
}

#[cfg(test)]
mod tests;
