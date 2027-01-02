//! `FlatSB_GetScrollProp`。

use sake_save::Save;
use sake_winapi::args::{Hwnd, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Flats, Probe, Request, Told, mismatched};
use crate::cases::Comctl32Case;
use crate::flat::{PropAsk, prop_read};

/// `FlatSB_GetScrollProp` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Reading {
    /// 版を尋ねた。
    Version(Hwnd, u32, u32),
    /// ウィンドウを調べた。
    Probed(u32, u32),
}

/// `FlatSB_GetScrollProp(ウィンドウ, 性質, 値の受け取り先)`。版 6 は何も書かずに 0。版 5.82 は [`prop_read`] の通り値を書く。最後のエラーは
/// 変えない。無いウィンドウは扱わない。
pub struct GetScrollProp;

impl Operation for GetScrollProp {
    type Args = (Hwnd, Index, Va);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Reading;

    fn start(_: Flats<'_>, (hwnd, index, out): Self::Args) -> Result<Step<Request, Reading>, Halt> {
        Ok(Step::Ask(Request::Version6, Reading::Version(hwnd, index.0, out.get())))
    }

    fn resume(mut state: Flats<'_>, next: Reading, reply: Told) -> Result<Step<Request, Reading>, Halt> {
        match (next, reply) {
            (Reading::Version(..), Told::Version6(true)) => Ok(Step::Done(Answer::new(0))),
            (Reading::Version(hwnd, index, out), Told::Version6(false)) => {
                let set = state.windows.get(&hwnd).filter(|flat| flat.active).map(|flat| flat.props);
                if set.is_none() {
                    return Ok(Step::Ask(Request::Probe(hwnd), Reading::Probed(index, out)));
                }
                let read = prop_read(PropAsk { index, set }).ok_or(Halt::Refused(Comctl32Case::FlatReadProperty.into()))?;
                state.guest.write(Va::new(out), &read.value.to_le_bytes())?;
                Ok(Step::Done(Answer::new(read.answer)))
            }
            (Reading::Probed(index, out), Told::Probe(Probe::Window { .. })) => {
                let read = prop_read(PropAsk { index, set: None }).ok_or(Halt::Refused(Comctl32Case::FlatReadProperty.into()))?;
                state.guest.write(Va::new(out), &read.value.to_le_bytes())?;
                Ok(Step::Done(Answer::new(read.answer)))
            }
            (Reading::Probed(..), Told::Probe(Probe::Absent(_))) => Err(Halt::Refused(Comctl32Case::FlatReadProperty.into())),
            (Reading::Version(..) | Reading::Probed(..), _) => Err(mismatched()),
        }
    }
}
