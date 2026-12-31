//! ゲストの作った源の上の、形式の変換器の初期化。ゲストの方法の呼び出し、物を作って消すこと、源の色を読むことは殻で、
//! [`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicguestconv.golden・guest/wicguestcut.golden) で測った。
//! - 初期化は QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、GetSize の順に聞く。変換があれば、続けて
//!   QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetPixelFormat、GetSize、(索引の源なら) CopyPalette を聞く。
//!   大きさはこのとき決まる。
//! - 初めの形式か大きさで断れば、源の参照を一つ持って、もう一度初期化できる。後で断れば、参照を二つ持ったまま使えない。
//!   できた変換器は源の参照を三つ持つ。

use std::rc::Rc;

use sake_core::end::Broken;
use sake_image::{Container, Converting, Dither, Errors, Format, Order, Palette, Size, clear_below};
use sake_num::guid;
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::choosing::{chosen_dither, clears, target_colors};
use super::initializing::Asked;
use super::{Converter, OUTSIDE_HOLDS, Ready, Shown, refusal};
use crate::answering::{Stop, foreign, stepped};
use crate::guestly::{alone, ask_format, ask_size, called, failed, format_in, size_in};
use crate::object::Object;
pub use crate::object::calls::State;
use crate::refusal::{Refusal, code};
use crate::words::entries;

use super::initializing::converter;

mod finishing;
mod replies;
#[cfg(test)]
mod tests;
mod types;

pub use types::{Init, Next, Plan, Resume, Supplied, Wanted};

/// IUnknown の QueryInterface。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// CopyPalette。
const COPY_PALETTE: u32 = 6;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16_811B_6A43_4EC9_B713_3D5A_0C13_B940);
/// 形式の変換器が、変換を決めた後で源に尋ねるインターフェイス (CI の windows-2025 で IID を測った)。
const IID_CONVERTING: [u8; 16] = guid(0x7543_696A_BC8D_46B0_5F81_8D95_7289_72BE);

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Stop>;

/// 初期化を始める。
///
/// # 契約
/// - 拒む: 初期化した後は WINCODEC_ERR_WRONGSTATE、0〜100 でないしきい値は E_INVALIDARG。源の表を読めなければ access violation
/// - 後: 源のインターフェイスを尋ねる @test(sake_windowscodecs_core::converting::outside::tests::a_source_of_the_same_format_is_held_three_times)
pub fn start(mut state: State<'_>, init: Init) -> Result<Step<Wanted, Next>, Halt> {
    stepped(begun(&mut state, init))
}

/// 頼みが済んだ後。
///
/// # 契約
/// - 拒む: 源がほかのインターフェイスに答えれば `ForeignInterface`、知らない形式なら `UnmeasuredFormat` で止まる
/// - 後: 次の頼みか、初期化の答え @test(sake_windowscodecs_core::converting::outside::tests::a_source_of_the_same_format_is_held_three_times) @test(sake::guests wicguestconv::the_default_host_matches_windows) @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
    stepped(match supplied {
        Supplied::Returned(returned) => replies::returned(&mut state, next, &returned),
        Supplied::Made(made) => replies::made(&mut state, next, made),
        Supplied::Format(format) => replies::format(&mut state, next, format),
        Supplied::Colors(value) => replies::colors(&mut state, next, value),
        Supplied::Done => replies::done_asking(&mut state, next),
    })
}

/// 引数を確かめて、源に聞き始める。
fn begun(state: &mut State<'_>, init: Init) -> Stepped {
    converter(state, init.this)?.open()?;
    clear_below(init.asked.threshold).ok_or(Refusal::InvalidArgument)?;
    queried(state, init.source, IID_TRANSFORM, Next::Transform(init))
}

/// インターフェイス `iid` を尋ねる。源が WIC の物なら、尋ねた後の続きをそのまま行う。
fn queried(state: &mut State<'_>, source: u32, iid: [u8; 16], next: Next) -> Stepped {
    if state.objects.kind_ref(source).is_some() {
        return replies::returned(state, next, &Returned { value: E_NOINTERFACE, blocks: Vec::new() });
    }
    let args = vec![Argument::Block(iid.to_vec()), Argument::Block(vec![0; 4])];
    called(&mut state.guest, source, QUERY_INTERFACE, args, next)
}

/// 答え `value` で終える。
const fn done(value: u32) -> Step<Wanted, Next> {
    Step::Done(Answer::new(value))
}

/// 頼みと違う答え。
fn misplaced() -> Stop {
    Halt::Broken(Broken::State("変換器の初期化の頼みと違う答えが届いた")).into()
}
