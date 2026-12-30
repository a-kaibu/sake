//! IDirect3D9::CreateDevice と IDirect3DDevice9::CreateAdditionalSwapChain・Reset。
//!
//! 実機 (guest/d3d9init.golden): 窓の装置は裏の面の大きさ 0 を描く窓のクライアント領域、形式 0 を今の表示の形式、数 0 を 1 とし、
//! 決めた値を D3DPRESENT_PARAMETERS に書き戻す。COM の区画は装置、スワップチェーン、裏の面、深度の面の順に取る。

use sake_user32_core::windows::Windows;
use sake_winapi::args::{ComObject, Flags, Hwnd, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::adapter::Tables;
use super::calling::{Calling, device, read_words, refused, write_words};
use super::cases::D3d9Case;
use super::object::ComKind;
use super::present::{Defaults, FLIP, Present, refused as refused_words};
use crate::common::lives::Cleanup;
use crate::common::{D3D_OK, INVALIDCALL};

mod build;
pub mod reset;
#[cfg(test)]
mod tests;

pub use build::Planned;

/// 装置を作る方法と作り直す方法の借りる状態。
pub struct Framing<'a> {
    /// オブジェクトの表とゲストのメモリ。
    pub calling: Calling<'a>,
    /// 測った答えの表。
    pub tables: &'a Tables,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// CreateDevice が装置を作ったことがあるか。
    pub device_made: &'a mut bool,
}

/// 装置を作る方法と作り直す方法の頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// この順に COM の区画を取る。答えは番地。
    Objects(Vec<ComKind>),
    /// 呼んだスレッドの x87 の計算を単精度にする。
    SinglePrecision,
    /// 消えた物の領域と区画を返す。
    Reclaim(Cleanup<Va>),
}

impl Ask for Request {
    type Reply = Vec<u32>;
}

/// 出す窓と、その窓で決めた設定。
///
/// # 契約
/// - 拒む: 出す窓が無ければ止まる
/// - 後: 出す窓 (設定の窓が 0 なら `fallback`) と、その窓のクライアント領域と今の表示モードで決めた設定。設定の窓は渡した語のまま @test(tests::the_window_fills_the_empty_fields)
fn settle(windows: &Windows, tables: &Tables, asked: Present, fallback: u32) -> Result<(u32, Present), Halt> {
    let window = if asked.window == 0 { fallback } else { asked.window };
    let (width, height) = windows.get(&Hwnd(window)).ok_or_else(|| refused(D3d9Case::WindowMissing))?.client().size();
    let [_, _, _, format] = tables.display_mode;
    Ok((window, asked.settled(Defaults { width, height, format })))
}

/// 測った組の設定 `words`。
fn parsed(words: [u32; 14]) -> Result<Present, Halt> {
    Present::from_words(words).filter(|asked| asked.swap != FLIP).ok_or_else(|| refused(D3d9Case::PresentParameters))
}

/// 決めた設定を `present` へ書き戻し、作ったオブジェクト `made` を `out` へ書く。
fn hand_made(calling: &mut Calling<'_>, (present, settled): (Va, &Present), (out, made): (Va, u32)) -> Result<(), Halt> {
    write_words(&mut calling.guest, present, &settled.words())?;
    write_words(&mut calling.guest, out, &[made])
}

/// CreateDevice と CreateAdditionalSwapChain の、頼みの後にすること。
pub mod making {
    use super::*;
    use sake_save::Save;

    /// 装置の引数。
    pub type DeviceArgs = (ComObject, Index, ValueType, Hwnd, Flags, Va, Va);

    /// D3DCREATE_FPU_PRESERVE。
    const FPU_PRESERVE: u32 = 2;
    /// D3DPRESENT_INTERVAL_ONE。
    const INTERVAL_ONE: u32 = 1;

    /// CreateDevice の、区画の後にすること。
    #[derive(Clone, Debug, Save)]
    pub enum Waiting {
        /// 区画を取った。
        Objects(Planned),
        /// 単精度にした。
        Precision {
            /// 作った装置。
            made: u32,
            /// 決めた設定。
            settled: Present,
            /// 設定の番地。
            present: Va,
            /// 装置を書く番地。
            out: Va,
        },
    }

    /// 装置を作ったことを覚え、最後のエラーを決めて値を書き戻す。
    fn finish(state: Framing<'_>, made: u32, settled: &Present, (present, out): (Va, Va)) -> Result<Step<Request, Waiting>, Halt> {
        let Framing { mut calling, device_made, .. } = state;
        let again = core::mem::replace(device_made, true);
        hand_made(&mut calling, (present, settled), (out, made))?;
        let error = if again && settled.interval != INTERVAL_ONE { sake_winapi::error::WinError::ACCESS_DENIED } else { sake_winapi::error::WinError::SUCCESS };
        Ok(Step::Done(Answer::fail(error, D3D_OK)))
    }

    /// IDirect3D9::CreateDevice。
    pub struct CreateDevice;

    impl Operation for CreateDevice {
        type Args = DeviceArgs;
        type State<'a> = Framing<'a>;
        type Ask = Request;
        type Next = Waiting;

        /// # 契約
        /// - 拒む: IDirect3D9 でない、既定のアダプターの HAL でない装置、測っていない振る舞いの旗か D3DPRESENT_PARAMETERS、無い窓、読めない設定なら止まる
        /// - 後: 装置、スワップチェーン、裏の面、深度の面の区画を頼む @test(super::tests::a_device_is_made_with_its_parts)
        fn start(state: Framing<'_>, (this, adapter, kind, focus, behavior, present, out): DeviceArgs) -> Result<Step<Request, Waiting>, Halt> {
            let Framing { mut calling, tables, windows, .. } = state;
            super::super::factory::factory(calling.objects, this)?;
            if (adapter.0, kind.0) != (0, 1) {
                return Err(refused(D3d9Case::DeviceType));
            }
            tables.device_caps(behavior.0).ok_or_else(|| refused(D3d9Case::DeviceBehavior))?;
            let asked = parsed(read_words(&mut calling.guest, present)?)?;
            // 描く窓を渡さなければ、焦点の窓に描く。
            let (window, settled) = settle(windows, tables, asked, focus.0)?;
            let planned = Planned::device([this.0, adapter.0, kind.0, focus.0, behavior.0], settled, window, (present, out));
            Ok(Step::Ask(Request::Objects(planned.kinds()), Waiting::Objects(planned)))
        }

        /// # 契約
        /// - 後: 装置と部品を表に据え、要れば単精度にしてから、値を書き戻して D3D_OK。最後のエラーはプロセスで最初の装置か、間隔が D3DPRESENT_INTERVAL_ONE の装置なら 0、他は ERROR_ACCESS_DENIED @test(super::tests::a_device_is_made_with_its_parts)
        fn resume(mut state: Framing<'_>, next: Waiting, made: Vec<u32>) -> Result<Step<Request, Waiting>, Halt> {
            match next {
                Waiting::Objects(planned) => {
                    let (device, behavior) = planned.build(&mut state.calling, &made)?;
                    let Planned { settled, present, out, .. } = planned;
                    if behavior & FPU_PRESERVE == 0 {
                        Ok(Step::Ask(Request::SinglePrecision, Waiting::Precision { made: device, settled, present, out }))
                    } else {
                        finish(state, device, &settled, (present, out))
                    }
                }
                Waiting::Precision { made, settled, present, out } => finish(state, made, &settled, (present, out)),
            }
        }
    }

    /// IDirect3DDevice9::CreateAdditionalSwapChain。
    pub struct CreateChain;

    impl Operation for CreateChain {
        type Args = (ComObject, Va, Va);
        type State<'a> = Framing<'a>;
        type Ask = Request;
        type Next = Planned;

        /// # 契約
        /// - 拒む: 装置でない、測っていない設定、無い窓、書けない出力先なら止まる
        /// - 後: [`refused_words`] の設定は NULL を書いて INVALIDCALL で設定は変わらず、読めない設定はアクセス違反の例外、他はスワップチェーンと裏の面の区画を頼む @test(super::tests::an_additional_chain_is_checked_before_it_is_made)
        fn start(state: Framing<'_>, (this, present, out): Self::Args) -> Result<Step<Request, Planned>, Halt> {
            let Framing { mut calling, tables, windows, .. } = state;
            let own = super::super::inquiry::chain(calling.objects, device(calling.objects, this.0)?.chain)?.settled.window;
            let words: [u32; 14] = calling.guest.words(present)?;
            if refused_words(&words) {
                write_words(&mut calling.guest, out, &[0])?;
                return Ok(Step::Done(Answer::new(INVALIDCALL)));
            }
            let asked = Present::from_words(words).ok_or_else(|| refused(D3d9Case::PresentParameters))?;
            let (window, settled) = settle(windows, tables, asked, own)?;
            let planned = Planned::chain(this.0, settled, window, (present, out));
            Ok(Step::Ask(Request::Objects(planned.kinds()), planned))
        }

        /// # 契約
        /// - 後: 参照 1 のスワップチェーンを表に据え、決めた設定を書き戻して D3D_OK @test(super::tests::an_additional_chain_is_checked_before_it_is_made)
        fn resume(mut state: Framing<'_>, planned: Planned, made: Vec<u32>) -> Result<Step<Request, Planned>, Halt> {
            let chain = planned.add(&mut state.calling, &made)?;
            hand_made(&mut state.calling, (planned.present, &planned.settled), (planned.out, chain))?;
            Ok(Step::Done(Answer::new(D3D_OK)))
        }
    }
}
