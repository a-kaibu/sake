//! IWICColorContext。
//!
//! 全て Windows 実機 (guest/wiccc.golden) で測った。色のコンテキストは空か、Exif の色の空間の番号か、ICC プロファイル。
//! 中身は確かめず、渡されたバイトをそのまま持つ。

use std::rc::Rc;

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_core::end::Broken;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::answering::{Stop, foreign, given, put, settled};
use crate::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 色のコンテキストの中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum ColorContext {
    /// 初期化の前。
    #[default]
    Empty,
    /// Exif の色の空間の番号。
    Exif(u32),
    /// ICC プロファイル。
    Profile(Rc<[u8]>),
}

impl ColorContext {
    /// プロファイルを持たせる。
    ///
    /// # Errors
    ///
    /// Exif の色の空間を持っていれば WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 中身はそのプロファイル @test(a_context_keeps_its_kind)
    pub fn load(&mut self, profile: Rc<[u8]>) -> Result<(), Refusal> {
        self.unnamed()?;
        *self = ColorContext::Profile(profile);
        Ok(())
    }

    /// Exif の色の空間の番号にする。
    ///
    /// # Errors
    ///
    /// プロファイルを持っていれば WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 中身はその番号 @test(a_context_keeps_its_kind)
    pub fn name(&mut self, space: u32) -> Result<(), Refusal> {
        if matches!(self, ColorContext::Profile(_)) {
            return Err(Refusal::WrongState);
        }
        *self = ColorContext::Exif(space);
        Ok(())
    }

    /// ファイルを読む前に空にする。開けなければ空のまま。
    ///
    /// # Errors
    ///
    /// Exif の色の空間を持っていれば WRONGSTATE。
    ///
    /// # 契約
    /// - 後: 空 @test(a_context_keeps_its_kind)
    pub fn clear(&mut self) -> Result<(), Refusal> {
        self.unnamed()?;
        *self = ColorContext::Empty;
        Ok(())
    }

    const fn unnamed(&self) -> Result<(), Refusal> {
        if matches!(self, ColorContext::Exif(_)) { Err(Refusal::WrongState) } else { Ok(()) }
    }

    /// WICColorContextType。
    const fn kind(&self) -> u32 {
        match self {
            ColorContext::Empty => 0,
            ColorContext::Profile(_) => 1,
            ColorContext::Exif(_) => 2,
        }
    }
}

/// 色のコンテキストの物を番地で引く。
pub trait Colors {
    /// 番地 `at` の色のコンテキスト。色のコンテキストでなければ `None`。
    fn color(&self, at: u32) -> Option<&ColorContext>;
    /// [`Colors::color`] を書き換えられる形で。
    fn color_mut(&mut self, at: u32) -> Option<&mut ColorContext>;
}

/// 色のコンテキストの方法の借りる状態。
pub struct State<'a> {
    /// 色のコンテキストの物。
    pub colors: &'a mut dyn Colors,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    fn held(&self, this: ComObject) -> Result<&ColorContext, Halt> {
        self.colors.color(this.0).ok_or_else(foreign)
    }

    fn held_mut(&mut self, this: ComObject) -> Result<&mut ColorContext, Halt> {
        self.colors.color_mut(this.0).ok_or_else(foreign)
    }
}

/// IWICColorContext::InitializeFromMemory。
///
/// # 契約
/// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる。読めなければ access violation
/// - 後: NULL は E_INVALIDARG、Exif を持てば WINCODEC_ERR_WRONGSTATE。他はバイトの写しを持って S_OK @test(sake::guests wiccc::the_default_host_matches_windows) @test(sake_windowscodecs_core::color::tests::a_profile_comes_back)
pub fn initialize_from_memory(mut state: State<'_>, (this, data, len): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    state.held(this)?;
    settled((|| {
        given(data.get())?;
        let len = usize::try_from(len.0).map_err(|_| Refusal::InvalidArgument)?;
        let bytes = state.guest.read_vec(data, len)?;
        Ok(state.held_mut(this)?.load(bytes.into())?)
    })())
}

/// IWICColorContext::InitializeFromExifColorSpace。
///
/// # 契約
/// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる
/// - 後: プロファイルを持てば WINCODEC_ERR_WRONGSTATE。他はどの番号もそのまま持って S_OK @test(sake::guests wiccc::the_default_host_matches_windows)
pub fn initialize_from_exif_color_space(mut state: State<'_>, (this, space): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    let named = state.held_mut(this)?.name(space.0);
    settled(named.map_err(Stop::Refused))
}

/// IWICColorContext::GetType。
///
/// # 契約
/// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は空が 0、プロファイルが 1、Exif が 2 @test(sake::guests wiccc::the_default_host_matches_windows)
pub fn get_type(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let kind = state.held(this)?.kind();
    settled(put(&mut state.guest, out, &kind.to_le_bytes()))
}

/// IWICColorContext::GetExifColorSpace。
///
/// # 契約
/// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は Exif の番号、Exif でなければ 0xffffffff @test(sake::guests wiccc::the_default_host_matches_windows) @test(sake_windowscodecs_core::color::tests::a_context_tells_its_space)
pub fn get_exif_color_space(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let space = match state.held(this)? {
        ColorContext::Exif(space) => *space,
        ColorContext::Empty | ColorContext::Profile(_) => u32::MAX,
    };
    settled(put(&mut state.guest, out, &space.to_le_bytes()))
}

/// IWICColorContext::GetProfileBytes。
///
/// # 契約
/// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: プロファイルが無ければ WINCODEC_ERR_NOTINITIALIZED。長さの出力先の NULL は E_INVALIDARG。他は長さを書き、置き場が NULL なら S_OK、足りなければ WINCODEC_ERR_INSUFFICIENTBUFFER、足りれば写して S_OK @test(sake::guests wiccc::the_default_host_matches_windows) @test(sake_windowscodecs_core::color::tests::a_profile_comes_back)
pub fn get_profile_bytes(mut state: State<'_>, (this, room, buffer, actual): (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let ColorContext::Profile(profile) = state.held(this)?.clone() else {
        return settled(Err(Stop::Refused(Refusal::NotInitialized)));
    };
    settled((|| {
        let len = u32::try_from(profile.len()).map_err(|_| Refusal::ValueOverflow)?;
        put(&mut state.guest, actual, &len.to_le_bytes())?;
        if buffer.get() == 0 {
            return Ok(());
        }
        if room.0 < len {
            return Err(Refusal::InsufficientBuffer.into());
        }
        Ok(state.guest.write(buffer, &profile)?)
    })())
}

/// 名前のファイルを開き、読み終えた答えでそのまま呼び出しを終える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    /// 色のコンテキスト。
    pub this: u32,
    /// UTF-16 の名前。
    pub name: Va,
}

impl Ask for Open {
    type Reply = ();
}

/// 殻が答えるので、続きは来ない。
#[derive(Clone, Copy, Debug, Save)]
pub struct Opening;

/// IWICColorContext::InitializeFromFilename。
pub struct InitializeFromFilename;

impl Operation for InitializeFromFilename {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Open;
    type Next = Opening;

    /// # 契約
    /// - 拒む: 色のコンテキストでなければ `NotWicObject` で止まる
    /// - 後: 名前の NULL は E_INVALIDARG、Exif を持てば WINCODEC_ERR_WRONGSTATE。他は空にしてファイルを開く @test(sake::guests wiccc::the_default_host_matches_windows) @test(sake_windowscodecs_core::color::tests::a_file_is_asked_for_by_name)
    fn start(mut state: State<'_>, (this, name): Self::Args) -> Result<Step<Open, Opening>, Halt> {
        state.held(this)?;
        let cleared = match given(name.get()) {
            Ok(()) => state.held_mut(this)?.clear(),
            Err(refusal) => Err(refusal),
        };
        match cleared {
            Ok(()) => Ok(Step::Ask(Open { this: this.0, name }, Opening)),
            Err(refusal) => Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?)),
        }
    }

    /// # 契約
    /// - 拒む: 開く頼みの答えは届かない
    /// - 後: 進まない @test(sake_windowscodecs_core::color::tests::a_file_is_asked_for_by_name)
    fn resume(_: State<'_>, Opening: Opening, (): ()) -> Result<Step<Open, Opening>, Halt> {
        Err(Halt::Broken(Broken::State("ファイルを開く頼みに答えが届いた")))
    }
}
