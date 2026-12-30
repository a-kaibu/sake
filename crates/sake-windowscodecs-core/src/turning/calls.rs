//! IWICBitmapClipper::Initialize。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicguest.golden) で測った。一度だけ初期化でき、断った初期化は何も
//! 残さない。ゲストの作った源は、大きさを聞いてから参照を一つ増やす。

use sake_image::Size;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::guestly::{method, words_at};
use crate::object::Object;
use crate::rect::{Words, clipped};
use crate::refusal::Refusal;
use crate::source::{Objects, Unread, facts, reads_guest};
use crate::turning::Clipper;

#[cfg(test)]
mod tests;

/// IUnknown::AddRef の番号。
const ADD_REF: u32 = 1;
/// IWICBitmapSource::GetSize の番号。
const GET_SIZE: u32 = 3;

/// 初期化の方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 呼んだ源の方法が戻った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Initializing {
    /// 源の大きさを聞いた。
    Sized {
        /// 切り抜き。
        this: u32,
        /// 源。
        source: u32,
        /// 頼まれた矩形の語。
        words: Words,
    },
    /// 源の参照を増やした。答えは大きさを聞いた答え。
    Referenced(u32),
}

/// 源をたどって答えられない訳の止まり方。
fn unread(unread: Unread) -> Stop {
    match unread {
        Unread::Refused(refusal) => Stop::Refused(refusal),
        Unread::Foreign => Stop::Halted(Halt::Refused(WindowscodecsCase::ForeignSource.into())),
        Unread::Stranger | Unread::Missing => Stop::Halted(foreign()),
    }
}

impl State<'_> {
    /// 初期化の前の切り抜き `this` を、源 `under` の矩形 `rect` の上の切り抜きにする。
    fn held(&mut self, this: u32, under: u32, rect: Va) -> Result<(), Stop> {
        if under == 0 || rect.get() == 0 {
            return Err(Refusal::InvalidArgument.into());
        }
        let size = facts(self.objects, under).map_err(unread)?.size;
        let rect = clipped(words_at(&mut self.guest, rect)?, size)?;
        self.objects.add_ref(under, foreign())?;
        *self.objects.kind_mut(this).ok_or_else(foreign)? = Object::Clipper(Some(Clipper { source: under, rect }));
        Ok(())
    }
}

/// IWICBitmapClipper::Initialize。
pub struct InitializeClipper;

impl Operation for InitializeClipper {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Invoke;
    type Next = Initializing;

    /// # 契約
    /// - 拒む: 切り抜きでない物は `NotWicObject` で止まる。矩形か源の表を読めなければ access violation
    /// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源か矩形の NULL・空の矩形・はみ出す矩形は E_INVALIDARG。ゲストの作った源は大きさを聞き、他は源の参照を一つ持って S_OK @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::turning::calls::tests::a_guest_source_is_sized_then_referenced)
    fn start(mut state: State<'_>, (this, under, rect): Self::Args) -> Result<Step<Invoke, Initializing>, Halt> {
        let guest_source = under.0 != 0 && (state.objects.kind_ref(under.0).is_none() || reads_guest(state.objects, under.0));
        match state.objects.kind_ref(this.0) {
            Some(Object::Clipper(None)) => {}
            Some(Object::Clipper(Some(_))) => return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::WrongState)))?)),
            Some(Object::GuestClipper(_)) if guest_source => return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::WrongState)))?)),
            _ => return Err(foreign()),
        }
        if !guest_source {
            return Ok(Step::Done(settled(state.held(this.0, under.0, rect))?));
        }
        if rect.get() == 0 {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        let words = words_at(&mut state.guest, rect)?;
        let args = vec![Argument::Value(under.0), Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])];
        Ok(Step::Ask(method(&mut state.guest, under.0, GET_SIZE, args)?, Initializing::Sized { this: this.0, source: under.0, words }))
    }

    /// # 契約
    /// - 拒む: 源の表を読めなければ access violation
    /// - 後: 大きさを聞く答えの失敗はそのまま返す。矩形がはみ出せば E_INVALIDARG、その間に初期化されていれば WINCODEC_ERR_WRONGSTATE。他は切り抜きにして源の AddRef を呼び、聞いた答えを返す @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::turning::calls::tests::a_guest_source_is_sized_then_referenced)
    fn resume(mut state: State<'_>, next: Initializing, returned: Returned) -> Result<Step<Invoke, Initializing>, Halt> {
        let (this, source, words) = match next {
            Initializing::Sized { this, source, words } => (this, source, words),
            Initializing::Referenced(value) => return Ok(Step::Done(Answer::new(value))),
        };
        if returned.value & 0x8000_0000 != 0 {
            return Ok(Step::Done(Answer::new(returned.value)));
        }
        let word = |at: usize| returned.blocks.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or_else(foreign);
        let rect = match clipped(words, Size { width: word(0)?, height: word(1)? }) {
            Ok(rect) => rect,
            Err(refusal) => return Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?)),
        };
        let held = state.objects.kind_mut(this).ok_or_else(foreign)?;
        if !matches!(held, Object::Clipper(None)) {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::WrongState)))?));
        }
        *held = Object::GuestClipper(Clipper { source, rect });
        let call = method(&mut state.guest, source, ADD_REF, vec![Argument::Value(source)])?;
        Ok(Step::Ask(call, Initializing::Referenced(returned.value)))
    }
}
