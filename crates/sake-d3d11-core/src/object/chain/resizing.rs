//! IDXGISwapChain::ResizeBuffers。

use sake_save::Save;
use sake_winapi::args::{ComObject, DxgiFormat, Flags, Number, Span};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::founding::back;
use super::spec::{ALLOW_TEARING, DISPLAY, MODE_SWITCH, MOST_BUFFERS, order};
use super::{E_INVALIDARG, INVALID_CALL, Screen, Seen, buffer_of, chain_mut, chain_of, window};
use crate::cases::D3d11CoreCase;
use crate::formats::support;
use crate::lives::{Id, Object, Objects};
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::lookup::object_of;
use crate::object::watching::Watching;

/// ResizeBuffers の途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Resizing {
    /// 窓の見え方を待つ。
    Sizing {
        /// 鎖。
        chain: Id,
        /// 前の裏の面。
        old: Id,
        /// 変えた後の説明 (寸法は渡した値)。
        desc: [u32; 12],
    },
    /// 裏の面を替えるのを待つ。
    Replaced {
        /// 鎖。
        chain: Id,
        /// 変えた後の説明。
        desc: [u32; 12],
    },
}

type Resized = Result<Step<Screen, Resizing>, Halt>;

/// 裏の面 `buffer` か、それを見る見え方を、ゲストが持っているか。
fn outstanding(objects: &Objects<Kind>, buffer: Id) -> Result<bool, Halt> {
    let seen = |object: &Object<Kind>| object.visible() && matches!(&object.kind, Kind::Child(Child::View(view)) if view.resource == buffer);
    Ok(object_of(objects, buffer)?.visible() || objects.find(seen).is_some())
}

/// IDXGISwapChain::ResizeBuffers。
///
/// # 契約
/// - 拒む: 鎖でない、測っていない旗か裏の面の数か形、寸法が 0 でウィンドウの中も 0
/// - 後: ゲストが裏の面か見え方を持てば DXGI_ERROR_INVALID_CALL、画面へ出せない形と DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING の有無を変える旗は E_INVALIDARG で、どれも変えない。他は文脈に結び付いた見え方を外し、中身が 0 の新しい裏の面にして S_OK。0 の数と形は前のまま、0 の寸法はウィンドウの中の寸法。最後のエラーは変えない @test(sake_d3d11_core::object::chain::tests::resizing_keeps_zero_words) @test(sake::guests d3d11swap::the_default_host_matches_windows) @test(sake::guests dxgilater::the_default_host_matches_windows)
/// - 順序: 新しい裏の面を持たせてから前の面を手放す
pub struct ResizeBuffers;

impl Operation for ResizeBuffers {
    type Args = (ComObject, Number, Span, Span, DxgiFormat, Flags);
    type State<'a> = Watching<'a>;
    type Ask = Screen;
    type Next = Resizing;

    fn start(state: Watching<'_>, (this, count, width, height, format, flags): Self::Args) -> Resized {
        let (id, chain) = chain_of(state.objects, this)?;
        let (hwnd, mut desc) = (chain.window, chain.desc);
        let old = buffer_of(state.objects, id)?;
        if outstanding(state.objects, old)? {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        if count.0 > MOST_BUFFERS || flags.0 & !(MODE_SWITCH | ALLOW_TEARING) != 0 {
            return Err(Halt::Refused(D3d11CoreCase::ResizeFlags.into()));
        }
        // 裂けを許すかは、鎖を作った時のまま変えられない。
        if (flags.0 ^ desc[11]) & ALLOW_TEARING != 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        if format.0 != 0 {
            if support(format.0) & DISPLAY == 0 {
                return Ok(Step::Done(Answer::new(E_INVALIDARG)));
            }
            order(format.0).map_err(|_| Halt::Refused(D3d11CoreCase::ChainFormat.into()))?;
            desc[2] = format.0;
        }
        [desc[0], desc[1]] = [width.0, height.0];
        desc[11] = flags.0;
        if count.0 != 0 {
            desc[7] = count.0;
        }
        Ok(Step::Ask(Screen::Face(hwnd), Resizing::Sizing { chain: id, old, desc }))
    }

    fn resume(state: Watching<'_>, next: Resizing, seen: Seen) -> Resized {
        match next {
            Resizing::Sizing { chain, old, mut desc } => {
                let (_, [wide, high]) = window(seen)?;
                let size = [if desc[0] == 0 { wide } else { desc[0] }, if desc[1] == 0 { high } else { desc[1] }];
                if size.contains(&0) {
                    return Err(Halt::Refused(D3d11CoreCase::ZeroChain.into()));
                }
                [desc[0], desc[1]] = size;
                match back(&desc)? {
                    Ok(buffer) => Ok(Step::Ask(Screen::Replace { chain, old, buffer: Box::new(buffer) }, Resizing::Replaced { chain, desc })),
                    Err(code) => Ok(Step::Done(Answer::new(code))),
                }
            }
            Resizing::Replaced { chain, desc } => {
                chain_mut(state.objects, chain)?.desc = desc;
                Ok(Step::Done(Answer::new(0)))
            }
        }
    }
}
