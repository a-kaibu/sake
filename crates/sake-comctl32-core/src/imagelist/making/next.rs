//! 作って変える関数の続き。

use sake_gdi32_core::dc::Hgdi;
use sake_save::Save;
use sake_winapi::args::ImageList;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Step};

use super::overlay::overlaid;
use super::{NOT_ADDED, add, add_masked, broken};
use crate::imagelist::ink::{Request, Told};
use crate::imagelist::{List, Lists};

/// 終わりに最後のエラーに置く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Noted {
    /// ERROR_INVALID_HANDLE。
    Handle,
    /// ERROR_INVALID_PARAMETER。
    Parameter,
}

/// 手順が済んだら覚える並びと、返す答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stored {
    /// 覚える並び。
    pub list: Box<List>,
    /// 手順の中で帯を作り直したときの、色の帯の番号 (マスクの帯は次)。
    pub slot: Option<u32>,
    /// 戻り値。
    pub value: u32,
    /// 最後のエラー。
    pub noted: Option<Noted>,
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 帯を作った。
    Created(Box<List>),
    /// 並びを覚えた。
    Inserted,
    /// 足すビットマップの形を尋ねた。
    Add {
        /// 並び。
        handle: u32,
        /// 色のビットマップ。
        image: u32,
        /// マスクのビットマップ。
        mask: u32,
    },
    /// 透かすビットマップの形を尋ねた。
    Masked {
        /// 並び。
        handle: u32,
        /// ビットマップ。
        image: u32,
        /// 透かす色。
        color: u32,
    },
    /// アイコンの面を写し取った。
    Icon {
        /// 並び。
        handle: u32,
        /// 番号。
        index: u32,
    },
    /// 重ねを置く画像のマスクを読んだ。
    Overlaid {
        /// 並び。
        handle: u32,
        /// 画像の番号。
        image: u32,
        /// 重ねの番号。
        number: u32,
    },
    /// 手順が済んだ。並びを覚えて答える。
    Store(u32, Stored),
    /// 手順が済んだ。画像は足せなかった。
    Refused,
}

/// 手順で作ったビットマップの `at` 番目。
fn made(ran: &[Hgdi], at: usize) -> Result<Hgdi, Halt> {
    ran.get(at).copied().ok_or(broken("作った帯"))
}

/// 続き。
pub(crate) fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
    match (rest, told) {
        (Next::Created(mut list), Told::Ran(ran)) => {
            list.image = made(&ran, 0)?;
            if list.mask.is_some() {
                list.mask = Some(made(&ran, 1)?);
            }
            Ok(Step::Ask(Request::Insert(List::clone(&list)), Next::Inserted))
        }
        (Next::Inserted, Told::Handle(handle)) => Ok(Step::Done(Answer::new(handle))),
        (Next::Add { handle, image, mask }, Told::Shape(shape)) => add(&state, ImageList(handle), Hgdi(image), mask, shape),
        (Next::Masked { handle, image, color }, Told::Shape(shape)) => add_masked(&state, ImageList(handle), Hgdi(image), color, shape),
        (Next::Store(handle, stored), Told::Ran(ran)) => {
            let mut list = List::clone(&stored.list);
            if let Some(slot) = stored.slot {
                let slot = usize::try_from(slot).map_err(|_| broken("帯の番号"))?;
                list.image = made(&ran, slot)?;
                if list.mask.is_some() {
                    list.mask = Some(made(&ran, slot.saturating_add(1))?);
                }
            }
            state.lists.insert(handle, list);
            Ok(Step::Done(match stored.noted {
                Some(Noted::Handle) => Answer::fail(WinError::INVALID_HANDLE, stored.value),
                Some(Noted::Parameter) => Answer::fail(WinError::INVALID_PARAMETER, stored.value),
                None => Answer::new(stored.value),
            }))
        }
        (Next::Overlaid { handle, image, number }, Told::Pixels(mask)) => overlaid(state, (handle, image, number), &mask),
        (Next::Refused, Told::Ran(_)) => Ok(Step::Done(Answer::new(NOT_ADDED))),
        _ => Err(broken("画像の並びの続きと答え")),
    }
}

