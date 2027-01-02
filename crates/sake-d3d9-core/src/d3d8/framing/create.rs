//! IDirect3D8::CreateDevice。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Flags, Hwnd, Index, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Built, Framing, Job, Next, Request, Stepped, advance, covering, invalid, put_count, put_format, refuse, surfaces, switching, words};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::device::{Behavior, behavior};
use crate::d3d8::equipment::{Framed, equipment, furnish};
use crate::d3d8::release::Full;
use crate::d3d8::settle::{Frame, Purpose, Verdict, settle, mode_refresh};
use crate::d3d8::state::Values;
use crate::d3d8::switch::Switch;
use crate::d3d8::words::write_words;

/// D3DCREATE_FPU_PRESERVE。
const FPU_PRESERVE: u32 = 2;
/// 測った振る舞いの旗 (D3DCREATE_FPU_PRESERVE・D3DCREATE_MULTITHREADED・頂点の処理・D3DCREATE_DISABLE_DRIVER_MANAGEMENT)。
const BEHAVIORS: u32 = 0x1F6;

/// CreateDevice の引数: IDirect3D8、アダプター、種類、窓、振る舞いの旗、頼み、出力先。
type Args = (ComObject, Index, ValueType, Hwnd, Flags, Va, Va);

/// IDirect3D8::CreateDevice。
pub struct CreateDevice<K>(PhantomData<K>);

impl<K: Framed + 'static> Operation for CreateDevice<K> {
    type Args = Args;
    type State<'a> = Framing<'a, K>;
    type Ask = Request;
    type Next = Next;

    /// IDirect3D8::CreateDevice。
    ///
    /// # 契約
    /// - 拒む: IDirect3D8 でない、測っていない頼みか振る舞いの旗、窓が無い、読めない引数、書けない出力先なら止まる
    /// - 後: 裏の面の数を書き戻し、参照 1 の装置を書いて D3D_OK。拒む頼みは NULL を書いて INVALIDCALL。最後のエラーは、頼みを見た後ならどちらも ERROR_ACCESS_DENIED @test(super::tests::a_window_device_is_opened_furnished_and_written) @test(super::tests::refusals_write_null) @test(sake::guests d3d8init::the_default_host_matches_windows)
    /// - 失敗: 変えうる objects — 装置を作った後で止まる
    fn start(state: Framing<'_, K>, (this, adapter, kind, focus, flags, present, out): Args) -> Stepped {
        let mut state = state;
        if !state.objects.get(&this.0).is_some_and(|object| object.kind.is_factory()) {
            return Err(Halt::Refused(D3d8Case::NotDirect3dObject.into()));
        }
        let declined = if adapter.0 != 0 || !matches!(kind.0, 1 | 2) {
            Some(invalid())
        } else {
            match behavior(flags.0) {
                Behavior::Accepted => None,
                Behavior::Refused => Some(invalid()),
                Behavior::Impure => Some(Answer::fail(WinError::SUCCESS, INVALIDCALL)),
            }
        };
        if let Some(answer) = declined {
            refuse(&mut state.guest, None, present, out)?;
            return Ok(Step::Done(answer));
        }
        if flags.0 & !BEHAVIORS != 0 {
            return Err(Halt::Refused(D3d8Case::DeviceBehavior.into()));
        }
        let asked = words(&mut state.guest, present)?;
        let verdict = settle(state.tables, asked, Purpose::Device).map_err(|case| Halt::Refused(case.into()))?;
        put_format(&mut state.guest, present, asked, verdict)?;
        let frame = match verdict {
            Verdict::Accepted(frame) => frame,
            Verdict::Refused => {
                refuse(&mut state.guest, None, present, out)?;
                return Ok(Step::Done(invalid()));
            }
            Verdict::Unmoded => {
                let screen = state.screen;
                return switching(state, Switch::new(None, Some(screen), None), Job::Refused { out });
            }
            Verdict::Corrected(count) => {
                refuse(&mut state.guest, Some(count), present, out)?;
                return Ok(Step::Done(Answer::fail(WinError::ACCESS_DENIED, INVALIDCALL)));
            }
        };
        let job = Job::Create { factory: this.0, creation: [adapter.0, kind.0, focus.0, flags.0], frame, present, out };
        let switch = if frame.full {
            let window = if frame.window == 0 { focus.0 } else { frame.window };
            let cover = Full { refresh: mode_refresh(asked), ..covering(state.windows, state.screen, window, None)? };
            Switch::new(None, Some([frame.width, frame.height]), Some(cover))
        } else {
            Switch::default()
        };
        switching(state, switch, job)
    }

    fn resume(state: Framing<'_, K>, next: Next, made: Vec<u32>) -> Stepped {
        advance(state, next, made)
    }
}

/// 画面の設定を戻した後の拒み。
pub(super) fn declined<K: Framed>(mut state: Framing<'_, K>, out: Va) -> Stepped {
    write_words(&mut state.guest, out, &[0])?;
    Ok(Step::Done(invalid()))
}

/// 作った装置 `device` の面を作る頼み。
pub(super) fn opened<K: Framed>(state: Framing<'_, K>, job: Job, cover: Option<Full>, device: u32) -> Stepped {
    let Job::Create { frame, present, out, .. } = job else {
        return Err(Halt::Refused(D3d8Case::NotDirect3dObject.into()));
    };
    let mut state = state;
    if let Some(full) = cover {
        state.full.insert(device, full);
    }
    super::furnishing(&mut state, Built { device, frame, present, out: Some(out), covered: cover.is_some() }, Values::new())
}

/// 作った面 `made` を装置に据える。
pub(super) fn furnished<K: Framed>(state: Framing<'_, K>, built: Built, kept: Values, made: &[u32]) -> Stepped {
    let Framing { objects, windows, .. } = &state;
    let focus = objects.get(&built.device).and_then(|object| object.kind.equipment()).map(|device| device.creation).ok_or_else(|| Halt::Refused(D3d8Case::NotDirect3dObject.into()))?;
    let (layout, window) = surfaces(windows, focus[2], built.frame)?;
    let assembled = layout.assemble(made, Frame { window, ..built.frame }).ok_or_else(|| Halt::Refused(D3d8Case::NotDirect3dObject.into()))?;
    furnish(state.objects, built.device, assembled, layout.size, kept)?;
    if built.out.is_some() && equipment(state.objects, built.device)?.creation[3] & FPU_PRESERVE == 0 {
        return Ok(Step::Ask(Request::SinglePrecision, Next::Rounding(built)));
    }
    finished(state, built)
}

/// 出力を書いて終える。
pub(super) fn finished<K: Framed>(mut state: Framing<'_, K>, Built { device, frame, present, out, covered }: Built) -> Stepped {
    put_count(&mut state.guest, present, frame.count)?;
    let Some(out) = out else {
        // 全画面の Reset は、画面を替えなくても最後のエラーを 0 にする。
        return Ok(Step::Done(if covered { Answer::fail(WinError::SUCCESS, D3D_OK) } else { Answer::new(D3D_OK) }));
    };
    write_words(&mut state.guest, out, &[device])?;
    Ok(Step::Done(Answer::fail(if covered { WinError::SUCCESS } else { WinError::ACCESS_DENIED }, D3D_OK)))
}
