//! IWICBitmapFlipRotator::Initialize。
//!
//! 全て Windows 実機 (guest/wicconvert.golden・guest/wicedge.golden・guest/wicguest.golden・guest/wicturned.golden) で測った。
//! - ゲストの作った源は、向きを変えた写し (IWICPlanarBitmapSourceTransform と IWICBitmapSourceTransform) を尋ねる。写しを持てば、源と
//!   写しに参照を足し、向きの指定の語をそのまま渡して DoesSupportTransform を尋ねる。できると答えれば大きさを聞き、形式は聞かずに
//!   終える。断られるか大きさが取れなければ、画素を読む道に移る。
//! - 画素を読む道は、形式と大きさを聞いて、源の参照を一つ持つ。

use sake_image::{Container, Format, Turn};
use sake_num::guid;
use sake_save::Save;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, foreign, settled};
use crate::cases::WindowscodecsCase;
use crate::foreign::{Direct, Turner as Outside};
use crate::format::format_of;
use crate::guestly::method;
use crate::listed::Listed;
use crate::holds::Kind;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::scaling::State as Scaling;
use crate::source::{Objects, Unread, facts, reads_guest, streamed};
use crate::turning::{Turner, Turning};

mod asking;
#[cfg(test)]
mod tests;

use asking::{answered, queried};

/// IUnknown::QueryInterface の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown::AddRef の番号。
const ADD_REF: u32 = 1;
/// IUnknown::Release の番号。
const RELEASE: u32 = 2;
/// IWICBitmapSource::GetSize の番号。
const GET_SIZE: u32 = 3;
/// IWICBitmapSource::GetPixelFormat の番号。
const GET_PIXEL_FORMAT: u32 = 4;
/// IWICBitmapSourceTransform::DoesSupportTransform の番号。
const SUPPORTS: u32 = 6;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IWICPlanarBitmapSourceTransform。
const IID_PLANAR: [u8; 16] = guid(0x3AFF9CCE_BE95_4303_B927_E7D16FF4A613);
/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16811B_6A43_4EC9_B713_3D5A0C13B940);
/// IWICBitmap。
const IID_BITMAP: [u8; 16] = guid(0x0000_0121_A8F2_4877_BA0A_FD2B_6645_FB94);

/// 初期化の方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// ゲストの作った源を尋ねながら初期化する物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asking {
    /// 向きの変換。
    this: u32,
    /// 源。
    source: u32,
    /// 向き。
    turn: Turn,
    /// 向きの指定の語。
    options: u32,
    /// 源の向きを変えた写しのインターフェイス。無ければ 0。
    transform: u32,
}

/// 呼んだ源の方法が戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Rotating {
    /// 写し (planar) を尋ねた。
    Planar(Asking),
    /// 写しを尋ねた。
    Transform(Asking),
    /// 源に参照を足した。
    SourceHeld(Asking),
    /// 写しのインターフェイスに参照を足した。
    TransformHeld(Asking),
    /// DoesSupportTransform を尋ねた。
    Supports(Asking),
    /// 写しの道の大きさを聞いた。
    Sized(Asking),
    /// 画素を読む道の形式を聞いた。
    Formatted(Asking),
    /// IWICBitmap を尋ねた。
    Bitmap(Asking, Format),
    /// 画素を読む道の大きさを聞いた。
    Read(Asking, Format),
    /// 参照を返している。残りの呼び出し (物と番号) と、終えたときの答え。
    Releasing {
        /// 残り。
        rest: Vec<(u32, u32)>,
        /// 答え。
        code: u32,
    },
}

/// 進む先。
type Stepped = Result<Step<Invoke, Rotating>, Halt>;

/// 拒みの答え。
fn refused(refusal: Refusal) -> Stepped {
    Ok(Step::Done(settled(Err(Stop::Refused(refusal)))?))
}

impl State<'_> {
    /// ゲストの作った源の上でない初期化。
    fn turned(&mut self, this: u32, under: u32, options: u32) -> Stepped {
        let Some(Object::Turner(state)) = self.objects.kind_ref(this) else { return Err(foreign()) };
        if matches!(state, Turning::Ready(_)) {
            return refused(Refusal::WrongState);
        }
        if under == 0 {
            return refused(Refusal::InvalidArgument);
        }
        let (stop, first) = match self.looked_up(under) {
            Ok(()) => return self.ready(this, under, options),
            Err(found) => found,
        };
        let Stop::Refused(refusal) = stop else {
            return settled(Err(stop)).map(Step::Done);
        };
        let next = if self.kind(under)? == Kind::Clipper {
            Turning::New
        } else {
            self.objects.add_ref(under, foreign())?;
            Turning::Refused(under)
        };
        *self.objects.kind_mut(this).ok_or_else(foreign)? = Object::Turner(next);
        let answer = settled(Err(Stop::Refused(refusal)))?;
        Ok(Step::Done(if first { Answer::fail(WinError::SUCCESS, answer.value) } else { answer }))
    }

    /// 源の大きさと形式が分かること。初期化していない大きさの変換は部品の表を引いて断る。二つ目の値は表を初めて引いた。
    fn looked_up(&mut self, under: u32) -> Result<(), (Stop, bool)> {
        if matches!(self.objects.kind_ref(under), Some(Object::Scaler(Scaling::New))) {
            let first = self.listed.reach(Listed::Everything);
            return Err((Stop::Refused(Refusal::ComponentNotFound), first));
        }
        let outside = match self.objects.kind_ref(under) {
            None => true,
            Some(Object::Bitmap(bitmap)) => bitmap.guest().is_some(),
            Some(_) => false,
        };
        if outside {
            return Err((Stop::from(Unread::Foreign), false));
        }
        facts(self.objects, under).map(drop).map_err(|unread| (Stop::from(unread), false))
    }

    fn kind(&self, at: u32) -> Result<Kind, Halt> {
        Ok(self.objects.kind_ref(at).ok_or_else(foreign)?.kind())
    }

    /// 向きの変換を初期化して、源の参照を持つ。
    fn ready(&mut self, this: u32, under: u32, options: u32) -> Stepped {
        let turner = Turner { source: under, kind: self.kind(under)?, turn: Turn::of_options(options) };
        for held in turner.holds() {
            self.objects.add_ref(held, foreign())?;
        }
        *self.objects.kind_mut(this).ok_or_else(foreign)? = Object::Turner(Turning::Ready(turner));
        Ok(Step::Done(Answer::new(0)))
    }
}

/// IWICBitmapFlipRotator::Initialize。
pub struct InitializeFlipRotator;

impl Operation for InitializeFlipRotator {
    type Args = (ComObject, ComObject, EnumNumber);
    type State<'a> = State<'a>;
    type Ask = Invoke;
    type Next = Rotating;

    /// # 契約
    /// - 拒む: 向きの変換でない物は `NotWicObject` で、源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
    /// - 後: 初期化した後は WINCODEC_ERR_WRONGSTATE、源の NULL は E_INVALIDARG、初期化していない源はその源の答え (切り抜きの他は、その源の参照を一つ持つ。もう一度初期化でき、そのとき古い参照は減らさない)。他は源の参照を持って S_OK。ゲストの作った源は尋ねながら初期化する @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows) @test(sake_windowscodecs_core::turning::rotating::tests::a_guest_source_is_asked_until_it_is_held)
    fn start(mut state: State<'_>, (this, under, options): Self::Args) -> Stepped {
        let guest_source = under.0 != 0 && (state.objects.kind_ref(under.0).is_none() || reads_guest(state.objects, under.0));
        // ゲームの流れの JPEG の絵は、Windows が変換の入口を通して読むので、絵を読む物として扱い、写すときに流れを読む。
        if !guest_source || streamed(state.objects, under.0) == Some(Container::Jpeg) {
            return state.turned(this.0, under.0, options.0);
        }
        match state.objects.kind_ref(this.0) {
            Some(Object::Turner(Turning::New | Turning::Refused(_))) => {}
            Some(Object::Turner(Turning::Ready(_)) | Object::GuestTurner(_) | Object::GuestDirect(_)) => return refused(Refusal::WrongState),
            _ => return Err(foreign()),
        }
        let asking = Asking { this: this.0, source: under.0, turn: Turn::of_options(options.0), options: options.0, transform: 0 };
        queried(state, under.0, IID_PLANAR, Rotating::Planar(asking))
    }

    /// # 契約
    /// - 拒む: 源の表を読めなければ access violation
    /// - 後: 次の呼び出しか、始めの方法の答え @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicturned::the_default_host_matches_windows) @test(sake_windowscodecs_core::turning::rotating::tests::a_guest_source_is_asked_until_it_is_held)
    fn resume(state: State<'_>, next: Rotating, returned: Returned) -> Stepped {
        answered(state, next, &returned)
    }
}
