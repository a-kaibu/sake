//! 描画の設定 (IDWriteRenderingParams) と描画の状態の控えを受け渡す方法。持つ所が変わるたびに、呼んだプログラムの設定の
//! AddRef と Release を呼ぶ (guest/d2dtarget.golden の params の行と guest/d2dbegin.golden の saved・restored の行)。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::canvases::Target;
use crate::canvases::clips::Targets;
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::state::{Block, State};

#[cfg(test)]
mod tests;

/// 描画先と、描画の状態の控え。
pub trait Keeps: Targets {
    /// 番地 `at` の控えの状態の語と描画の設定。
    fn block(&mut self, at: u32) -> Option<(&mut Block, &mut u32)>;
}

/// 受け渡す方法の借りる状態。
pub struct Handing<'a> {
    /// 描画先と控え。
    pub keeps: &'a mut dyn Keeps,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 呼ぶ設定の方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Counted {
    /// 設定。
    pub object: u32,
    /// AddRef なら `true`、Release なら `false`。
    pub add: bool,
}

/// まだ呼んでいない方法 (後ろから呼ぶ)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Owed {
    pub(crate) rest: Vec<Counted>,
}

type Handed = Result<Step<Invoke, Owed>, Halt>;

/// 持つ設定が `old` から `new` へ替わったときに、順に呼ぶ方法。`refs` は持つ所一つが持つ参照の数。
#[derive(Clone, Copy)]
struct Exchange {
    new: u32,
    old: u32,
    refs: usize,
}

impl Exchange {
    fn owed(self) -> Vec<Counted> {
        let held = |object: u32, add| core::iter::repeat_n(Counted { object, add }, if object == 0 { 0 } else { self.refs });
        held(self.new, true).chain(held(self.old, false)).collect()
    }
}

/// 番地 `at` の 4 バイトの語。
fn word(guest: &mut Guest<'_>, at: u32) -> Result<u32, Halt> {
    Ok(u32::from_le_bytes(guest.read::<4>(Va::new(at))?))
}

/// 初めの方法を呼ぶ。無ければ 0 を答える。方法の番地は呼ぶ直前に仮想関数の表から読む。
pub(crate) fn call(guest: &mut Guest<'_>, mut owed: Vec<Counted>) -> Handed {
    if owed.is_empty() {
        return Ok(Step::Done(Answer::new(0)));
    }
    let Counted { object, add } = owed.remove(0);
    let table = word(guest, object)?;
    let target = word(guest, table.wrapping_add(if add { 4 } else { 8 }))?;
    Ok(Step::Ask(Invoke { target, args: vec![Argument::Value(object)] }, Owed { rest: owed }))
}

/// 番地 `this` の描画先。
fn target<'b>(handing: &'b mut Handing<'_>, this: ComObject) -> Result<&'b mut Target, Halt> {
    handing.keeps.drawn(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 番地 `this` の控え。
fn block<'b>(handing: &'b mut Handing<'_>, this: ComObject) -> Result<(&'b mut Block, &'b mut u32), Halt> {
    handing.keeps.block(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 設定 `params` を `out` へ書いて、NULL でなければ AddRef を呼ぶ。
fn handed(mut guest: Guest<'_>, out: Va, params: u32) -> Handed {
    put(&mut guest, out, &[params])?;
    call(&mut guest, Exchange { new: params, old: 0, refs: 1 }.owed())
}

/// 呼ぶ方法を決めて呼び、戻りを見ずに次を呼ぶ操作。
macro_rules! handing {
    ($(#[$doc:meta])* $name:ident($($arg:ident: $type:ty),+) => $plan:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = ($($type,)+);
            type State<'a> = Handing<'a>;
            type Ask = Invoke;
            type Next = Owed;

            fn start(handing: Handing<'_>, ($($arg,)+): Self::Args) -> Handed {
                $plan(handing, $($arg),+)
            }

            fn resume(mut handing: Handing<'_>, next: Owed, _returned: Returned) -> Handed {
                call(&mut handing.guest, next.rest)
            }
        }
    };
}

handing! {
    /// ID2D1RenderTarget::SetTextRenderingParams。
    ///
    /// # 契約
    /// - 拒む: 描画先でない
    /// - 後: 持つ設定が替わり、新しい設定の AddRef を二回、古い設定の Release を二回呼ぶ @test(sake_d2d1_core::handing::tests::settings_are_exchanged) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    SetTextRenderingParams(this: ComObject, params: Va) => set_params
}

fn set_params(mut handing: Handing<'_>, this: ComObject, params: Va) -> Handed {
    let params = params.get();
    let old = core::mem::replace(&mut target(&mut handing, this)?.params, params);
    call(&mut handing.guest, Exchange { new: params, old, refs: 2 }.owed())
}

handing! {
    /// ID2D1RenderTarget::GetTextRenderingParams。
    ///
    /// # 契約
    /// - 拒む: 描画先でないか、NULL の出力先
    /// - 後: 持つ設定を書き、NULL でなければ AddRef を呼ぶ @test(sake_d2d1_core::handing::tests::settings_are_handed_out) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    GetTextRenderingParams(this: ComObject, out: Va) => get_params
}

fn get_params(mut handing: Handing<'_>, this: ComObject, out: Va) -> Handed {
    let params = target(&mut handing, this)?.params;
    handed(handing.guest, out, params)
}

handing! {
    /// ID2D1RenderTarget::SaveDrawingState。
    ///
    /// # 契約
    /// - 拒む: 描画先でないか、控えでない
    /// - 後: 控えに描画の状態と設定を写し、新しい設定の AddRef と古い設定の Release を一回ずつ呼ぶ @test(sake_d2d1_core::handing::tests::state_is_saved_and_restored) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    SaveDrawingState(this: ComObject, saved: ComObject) => save
}

fn save(mut handing: Handing<'_>, this: ComObject, saved: ComObject) -> Handed {
    let held = target(&mut handing, this)?;
    let (kept, params) = (Block { words: held.state.words(), modes: held.modes.numbers() }, held.params);
    let (state, slot) = block(&mut handing, saved)?;
    *state = kept;
    let old = core::mem::replace(slot, params);
    call(&mut handing.guest, Exchange { new: params, old, refs: 1 }.owed())
}

handing! {
    /// ID2D1RenderTarget::RestoreDrawingState。
    ///
    /// # 契約
    /// - 拒む: 描画先でないか、控えでない
    /// - 後: 控えの状態と設定を描画先に戻し、新しい設定の AddRef を二回、古い設定の Release を二回呼ぶ @test(sake_d2d1_core::handing::tests::state_is_saved_and_restored) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    RestoreDrawingState(this: ComObject, saved: ComObject) => restore
}

fn restore(mut handing: Handing<'_>, this: ComObject, saved: ComObject) -> Handed {
    target(&mut handing, this)?;
    let (kept, params) = block(&mut handing, saved)?;
    let (state, [blend, unit], params) = (State::new(kept.words), kept.modes, *params);
    let held = target(&mut handing, this)?;
    held.state = held.state.restored(state);
    held.modes = held.modes.blending(blend).measuring(unit);
    let old = core::mem::replace(&mut held.params, params);
    call(&mut handing.guest, Exchange { new: params, old, refs: 2 }.owed())
}

handing! {
    /// ID2D1DrawingStateBlock1::SetTextRenderingParams。
    ///
    /// # 契約
    /// - 拒む: 控えでない
    /// - 後: 持つ設定が替わり、新しい設定の AddRef と古い設定の Release を一回ずつ呼ぶ @test(sake_d2d1_core::handing::tests::settings_are_exchanged) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    SetBlockParams(this: ComObject, params: Va) => set_block
}

fn set_block(mut handing: Handing<'_>, this: ComObject, params: Va) -> Handed {
    let params = params.get();
    let old = core::mem::replace(block(&mut handing, this)?.1, params);
    call(&mut handing.guest, Exchange { new: params, old, refs: 1 }.owed())
}

handing! {
    /// ID2D1DrawingStateBlock1::GetTextRenderingParams。
    ///
    /// # 契約
    /// - 拒む: 控えでないか、NULL の出力先
    /// - 後: 持つ設定を書き、NULL でなければ AddRef を呼ぶ @test(sake_d2d1_core::handing::tests::settings_are_handed_out) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
    GetBlockParams(this: ComObject, out: Va) => get_block
}

fn get_block(mut handing: Handing<'_>, this: ComObject, out: Va) -> Handed {
    let params = *block(&mut handing, this)?.1;
    handed(handing.guest, out, params)
}
