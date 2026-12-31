//! IWICBitmap::SetPalette と SetResolution。ゲストの作った源の全体を写すのと、遅れて写す画素を写すのは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden・guest/wicpalette.golden・guest/wicwrap.golden・guest/wiclazy.golden) で測った。

use sake_core::end::Broken;
use sake_image::Palette;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::portable::DoubleBits;

use sake_num::Halves;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Bitmap, Pixels};
use crate::answering::{Stop, foreign, given, settled};
use crate::object::Object;
use crate::source::Objects;

pub mod locking;
#[cfg(test)]
mod tests;

/// ビットマップに入れるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Change {
    /// パレットの物の中身の写し。
    Palette(u32),
    /// 横と縦の解像度 (double の小さい桁の語から)。
    Resolution([u32; 4]),
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// ゲストの作った源 `source` の全体を写してから、`change` を入れる。呼び出しの答えは殻が決める。
    Fill {
        /// ビットマップ。
        this: u32,
        /// 源。
        source: u32,
        /// 写した後に入れるもの。
        change: Change,
    },
    /// 遅れて写すビットマップ `this` の画素を今写す。源が断れば、その答えで呼び出しを終える。
    Load {
        /// ビットマップ。
        this: u32,
    },
}

impl Ask for Wanted {
    type Reply = ();
}

/// 画素を写した後に入れるもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Waiting {
    /// ビットマップ。
    this: u32,
    /// 入れるもの。
    change: Change,
}

/// 借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Waiting>, Halt>;

impl State<'_> {
    /// パレットのポインタ `at` の中身。
    fn palette(&self, at: u32) -> Result<Palette, Stop> {
        given(at)?;
        if let Object::Palette(palette) = self.objects.kind_ref(at).ok_or_else(foreign)? { Ok(palette.clone()) } else { Err(foreign().into()) }
    }

    /// `this` のビットマップ。
    fn bitmap(&mut self, this: u32) -> Result<&mut Bitmap, Stop> {
        if let Object::Bitmap(bitmap) = self.objects.kind_mut(this).ok_or_else(foreign)? { Ok(bitmap) } else { Err(foreign().into()) }
    }

    /// 画素を持つビットマップ `this` に `change` を入れる。
    fn put(&mut self, this: u32, change: Change) -> Result<(), Stop> {
        match change {
            Change::Palette(at) => {
                let palette = self.palette(at)?;
                self.bitmap(this)?.palette = Some(palette);
            }
            Change::Resolution(resolution) => self.bitmap(this)?.resolution = resolution,
        }
        Ok(())
    }

    /// 入れる前の確かめ。画素をまだ写していなければ `true`。
    fn pending(&mut self, this: u32, change: Change) -> Result<bool, Stop> {
        if let Change::Palette(at) = change {
            self.palette(at)?;
        }
        Ok(matches!(self.bitmap(this)?.pixels, Pixels::Pending(_)))
    }

    /// 画素を持つビットマップ `this` に `change` を入れて答える。
    ///
    /// # Errors
    ///
    /// `this` がビットマップでないか、パレットの番地がパレットの物でない。
    ///
    /// # 契約
    /// - 拒む: ビットマップでない物と、パレットでないポインタは `NotWicObject` で止まる
    /// - 後: パレットの NULL は E_INVALIDARG。他はパレットの写しか解像度を持って S_OK @test(sake_windowscodecs_core::bitmap::calls::tests::a_change_lands_in_the_bitmap)
    pub fn applied(&mut self, this: ComObject, change: Change) -> Result<Answer, Halt> {
        settled(self.put(this.0, change))
    }
}

/// 写していないビットマップは源を写してもらい、遅れて写すものは画素を写してもらう。他はすぐ入れる。
fn started(mut state: State<'_>, this: u32, change: Change) -> Stepped {
    let waiting = Waiting { this, change };
    if let Some(Object::GuestBitmap(lazy)) = state.objects.kind_ref(this) {
        return Ok(Step::Ask(Wanted::Fill { this, source: lazy.source, change }, waiting));
    }
    match state.pending(this, change) {
        Ok(true) => Ok(Step::Ask(Wanted::Load { this }, waiting)),
        Ok(false) => state.applied(ComObject(this), change).map(Step::Done),
        Err(stop) => settled(Err(stop)).map(Step::Done),
    }
}

/// 画素を写し終えた後。
fn resumed(mut state: State<'_>, Waiting { this, change }: Waiting) -> Stepped {
    if matches!(state.objects.kind_ref(this), Some(Object::GuestBitmap(_))) {
        return Err(Halt::Broken(Broken::State("写していないビットマップの続き")));
    }
    state.applied(ComObject(this), change).map(Step::Done)
}

/// IWICBitmap::SetPalette。
pub struct SetPalette;

impl Operation for SetPalette {
    type Args = (ComObject, ComObject);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: ビットマップでない物と、パレットでないポインタは `NotWicObject` で止まる
    /// - 後: 写していないビットマップは源を写すことを頼む。他は NULL が E_INVALIDARG で、遅れて写すものは画素を写すことを頼み、残りはパレットの写しを持って S_OK (据え付けの間でもよい) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake_windowscodecs_core::bitmap::calls::tests::a_change_lands_in_the_bitmap)
    fn start(state: State<'_>, (this, palette): Self::Args) -> Stepped {
        started(state, this.0, Change::Palette(palette.0))
    }

    fn resume(state: State<'_>, next: Waiting, (): ()) -> Stepped {
        resumed(state, next)
    }
}

/// IWICBitmap::SetResolution。
pub struct SetResolution;

impl Operation for SetResolution {
    type Args = (ComObject, DoubleBits, DoubleBits);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: ビットマップでない物は `NotWicObject` で止まる
    /// - 後: 写していないビットマップは源を写すことを、遅れて写すものは画素を写すことを頼み、残りはどの値でも横と縦の解像度にして S_OK (据え付けの間でもよい) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows) @test(sake_windowscodecs_core::bitmap::calls::tests::a_change_lands_in_the_bitmap)
    fn start(state: State<'_>, (this, x, y): Self::Args) -> Stepped {
        let [x, y] = [x, y].map(|bits| Halves::of(bits.0));
        started(state, this.0, Change::Resolution([x.low, x.high, y.low, y.high]))
    }

    fn resume(state: State<'_>, next: Waiting, (): ()) -> Stepped {
        resumed(state, next)
    }
}
