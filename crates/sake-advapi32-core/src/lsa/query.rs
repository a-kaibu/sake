//! `LsaQueryInformationPolicy` (Windows 実機 guest/lsaquery.golden・x64lsaquery.golden)。
//!
//! 機械はドメインに入っていないワークグループ `WORKGROUP` の一台。監査の区分 (1・2・4) は開ける権利の組に要る権利が無いので
//! 拒まれ、他の区分は POLICY_VIEW_LOCAL_INFORMATION が要る。

#[cfg(test)]
mod tests;

use sake_winapi::word::Word;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Handle, Number};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::blocks::Field;
use super::call::{Block, Lsa, Pending, finish, give, granted, point, width};
use super::domains::machine_sid;
use crate::account::MACHINE_NAME;
use crate::cases::LsaCase;

/// ワークグループの名前。
pub const WORKGROUP: &str = "WORKGROUP";
/// POLICY_VIEW_LOCAL_INFORMATION。
const VIEW_LOCAL: u32 = 0x0001;
/// STATUS_INVALID_PARAMETER。
pub const INVALID_PARAMETER: u32 = 0xC000_000D;
/// STATUS_ACCESS_DENIED。
pub const ACCESS_DENIED: u32 = 0xC000_0022;
/// PolicyServerRolePrimary。
const PRIMARY: u32 = 3;

/// 区分 `class` をどう答えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 無い区分。受け取る所は NULL にする。
    Invalid,
    /// 無い区分 (13)。受け取る所に触れない。
    Untouched,
    /// 監査や秘密の区分。開ける権利の組では拒まれる。
    Guarded,
    /// POLICY_VIEW_LOCAL_INFORMATION で読める区分。
    Public,
}

/// 区分の番号の扱い。
///
/// # 契約
/// - 拒む: 16 より大きければ `None` (測っていない)
/// - 後: 0・9・10・11 は無い区分、13 は触れない、1・2・4 は守られ、残りは読める @test(the_classes_split_as_measured)
#[must_use]
pub const fn class_of(class: u32) -> Option<Class> {
    match class {
        0 | 9 | 10 | 11 => Some(Class::Invalid),
        13 => Some(Class::Untouched),
        1 | 2 | 4 => Some(Class::Guarded),
        3 | 5..=8 | 12 | 14..=16 => Some(Class::Public),
        _ => None,
    }
}

/// 読める区分 `class` の中身。
fn fields(class: u32, width: Word) -> Option<Vec<Field>> {
    let text = |name: &str| Field::Text(Some(name.to_owned()));
    Some(match class {
        3 => vec![text(WORKGROUP), Field::Null],
        5 | 14 => vec![text(MACHINE_NAME), Field::Sid(machine_sid())],
        6 => vec![Field::Word(PRIMARY)],
        // 複製の元は無い。
        7 => vec![Field::Text(None), Field::Text(None)],
        // ページプール・非ページプール・作業セットの上下・ページファイルの限度と、時間の限度 (8 バイトにそろえた 0)。
        8 => vec![
            Field::Long(0x0200_0000),
            Field::Long(0x0010_0000),
            Field::Long(0x0001_0000),
            Field::Long(0x0F00_0000),
            Field::Long(0),
            Field::Zeros(match width {
                Word::Narrow => 12,
                Word::Wide => 8,
            }),
        ],
        // ドメインに入っていない機械の機械アカウントは、番号が 0 で SID が無い。
        15 => vec![Field::Word(0), Field::Null],
        // 名前の無い区分。中身は 0 と、同じ塊の中を指す三つの番地。
        16 => {
            let (zeros, first, third) = match width {
                Word::Narrow => (72, 48, 72),
                Word::Wide => (104, 72, 104),
            };
            let tail = match width {
                Word::Narrow => 4,
                Word::Wide => 8,
            };
            vec![Field::Zeros(zeros), Field::Within(first), Field::Within(0), Field::Within(third), Field::Zeros(tail)]
        }
        // ワークグループには DNS の名前も領域の SID も無い。
        12 => vec![text(WORKGROUP), Field::Text(None), Field::Text(None), Field::Zeros(16), Field::Null],
        _ => return None,
    })
}

/// `LsaQueryInformationPolicy(PolicyHandle, InformationClass, Buffer)`。
pub struct QueryInformationPolicy;

impl Operation for QueryInformationPolicy {
    type Args = (Handle, Number, WordOut);
    type State<'a> = Lsa<'a>;
    type Ask = Allocate;
    type Next = Pending;

    fn start(state: Lsa<'_>, (handle, class, out): Self::Args) -> Result<Step<Allocate, Pending>, Halt> {
        let mut guest = state.guest;
        let granted = match granted(state.policies, handle.0)? {
            Ok(granted) => granted,
            Err(status) => return Ok(Step::Done(Answer::new(status))),
        };
        let unmeasured = || Halt::Refused(LsaCase::InformationClass.into());
        let status = match class_of(class.0).ok_or_else(unmeasured)? {
            Class::Untouched => return Ok(Step::Done(Answer::new(INVALID_PARAMETER))),
            Class::Invalid => INVALID_PARAMETER,
            Class::Guarded => ACCESS_DENIED,
            Class::Public if granted.0 & VIEW_LOCAL == 0 => ACCESS_DENIED,
            Class::Public => {
                let fields = fields(class.0, width(out)).ok_or_else(unmeasured)?;
                return give(vec![Block { out, fields }], 0, None);
            }
        };
        point(&mut guest, out, 0)?;
        Ok(Step::Done(Answer::new(status)))
    }

    fn resume(state: Lsa<'_>, next: Pending, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Pending>, Halt> {
        finish(state.guest, next, reply)
    }
}
