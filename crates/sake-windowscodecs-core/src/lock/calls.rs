//! IWICBitmapLock の方法。全て Windows 実機 (guest/wicbitmap.golden) で測った。

use sake_winapi::portable::WordOut;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::guestly::pointed;
use crate::answering::{told_guid, Stop, foreign, given, put, settled};

#[cfg(test)]
mod tests;

/// 据え付けの、方法が答えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// 矩形の幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// 行の幅。
    pub stride: u32,
    /// 置き場のバイト数。
    pub bytes: u32,
    /// 画素の先頭。
    pub at: u32,
    /// 画素の形式の GUID。
    pub format: [u8; 16],
}

/// 据え付けの物を番地で引く。
pub trait Holds {
    /// 番地 `at` の据え付け。据え付けでなければ `None`。
    fn held(&self, at: u32) -> Option<Held>;
}

/// 据え付けの方法の借りる状態。
pub struct State<'a> {
    /// 据え付けの物。
    pub locks: &'a dyn Holds,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// `this` の据え付け。
    fn at(&self, this: ComObject) -> Result<Held, Halt> {
        self.locks.held(this.0).ok_or_else(foreign)
    }

    /// 二つの語を、どちらも NULL でなければ順に書く。
    fn pair(&mut self, (first, second): (Va, Va), (a, b): (u32, u32)) -> Result<(), Stop> {
        given(first.get())?;
        given(second.get())?;
        self.guest.write(first, &a.to_le_bytes())?;
        Ok(self.guest.write(second, &b.to_le_bytes())?)
    }
}

/// IWICBitmapLock::GetSize。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は矩形の幅と高さを書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::lock::calls::tests::the_lock_is_told)
pub fn get_size(mut state: State<'_>, (this, width, height): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let held = state.at(this)?;
    settled(state.pair((width, height), (held.size.width, held.size.height)))
}

/// IWICBitmapLock::GetStride。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は行の幅を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::lock::calls::tests::the_lock_is_told)
pub fn get_stride(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let held = state.at(this)?;
    settled(put(&mut state.guest, out, &held.stride.to_le_bytes()))
}

/// IWICBitmapLock::GetDataPointer。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は置き場のバイト数と先頭を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::lock::calls::tests::the_lock_is_told)
pub fn get_data_pointer(mut state: State<'_>, (this, size, data): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    let held = state.at(this)?;
    let told = (|| -> Result<(), Stop> {
        given(size.get())?;
        given(data.at().get())?;
        state.guest.write(size, &held.bytes.to_le_bytes())?;
        Ok(pointed(&mut state.guest, data, held.at)?)
    })();
    settled(told)
}

/// IWICBitmapLock::GetPixelFormat。
///
/// # 契約
/// - 拒む: 据え付けでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は形式の GUID を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::lock::calls::tests::the_lock_is_told)
pub fn get_pixel_format(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told_guid(state.at(this).map(|held| held.format), state.guest, out)
}
