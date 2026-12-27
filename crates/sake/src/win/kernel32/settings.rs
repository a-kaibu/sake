//! プロセスとスレッドの、覚えて答えるだけの設定 (kernel32 のエラーモード・優先度の種類・優先度の上げ方・スタックの保証・
//! 電源の要求)。
//!
//! 測った規則 (guest/procthr.golden):
//! - プロセスのエラーモードはどのビットも覚える。SEM_NOALIGNMENTFAULTEXCEPT (4) は一度立てると降りない。スレッドのエラーモードは
//!   0x8003 の中のビットだけで、他を含めば ERROR_INVALID_PARAMETER で何も変えない。
//! - スレッドのスタックの保証は、ページに切り上げた大きさが前より大きいときだけ増える。0 は問うだけ。
//! - 電源の要求は、ES_CONTINUOUS を含むときだけ覚える。知らないビットを含めば 0 と ERROR_INVALID_PARAMETER。
//!
//! sake のスレッドの進め方と画面はこれらで変わらないので、設定は覚えて答えるだけ。

use sake_save::Save;
use crate::win::kernel32::class::Class;
use crate::win::PAGE;

/// ES_CONTINUOUS。
const CONTINUOUS: u32 = 0x8000_0000;
/// 電源の要求のビット (ES_CONTINUOUS・ES_SYSTEM_REQUIRED・ES_DISPLAY_REQUIRED・ES_AWAYMODE_REQUIRED)。
const EXECUTION_STATES: u32 = CONTINUOUS | AWAY_MODE | 3;
/// ES_AWAYMODE_REQUIRED ([`CONTINUOUS`] と共にだけ求められる)。
const AWAY_MODE: u32 = 0x40;
/// スタックの保証に使えない大きさ (見張りのページと、その前の 1 ページ)。
const GUARANTEE_MARGIN: u32 = 2 * PAGE;
/// プロセスの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Settings {
    /// エラーモード (SetErrorMode)。
    #[save(1)]
    pub error_mode: u32,
    /// 待ちの明けたスレッドの優先度を上げない (SetProcessPriorityBoost)。
    #[save(2)]
    pub boost_disabled: bool,
    /// 優先度の種類 (SetPriorityClass)。
    #[save(3)]
    pub class: Class,
    /// 背景の処理の最中か (SetPriorityClass の PROCESS_MODE_BACKGROUND_BEGIN から END まで)。
    #[save(4)]
    pub(super) background: bool,
}

/// スレッドの設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Habits {
    /// 待ちの明けたときに優先度を上げない (SetThreadPriorityBoost)。
    #[save(1)]
    pub boost_disabled: bool,
    /// エラーモード (SetThreadErrorMode、[`THREAD_MODES`] の中の値)。
    #[save(2)]
    pub error_mode: u32,
    /// 電源の要求 (SetThreadExecutionState、いつも [`CONTINUOUS`] を含む)。
    #[save(3)]
    execution: u32,
    /// スタックの溢れの例外の処理に残す大きさ (SetThreadStackGuarantee、ページの倍数)。
    #[save(4)]
    pub guarantee: u32,
}

impl Settings {
    /// 始めの設定 (親から受け継ぐエラーモードは 0)。
    pub(in crate::win) const START: Settings = Settings { error_mode: 0, boost_disabled: false, class: Class::Normal, background: false };

    /// 作るスレッドの始めの設定。
    ///
    /// # 契約
    /// - 後: [`Habits::START`] の、優先度の上げ方だけをプロセスのものにした設定 @kani(thread_settings)
    ///
    /// 篩型で絞らない: 整数を受け取らず、設定を写すだけ
    pub(in crate::win) const fn habits(self) -> Habits {
        Habits { boost_disabled: self.boost_disabled, ..Habits::START }
    }
}

impl Habits {
    /// 作ったばかりのスレッドの設定。
    pub(in crate::win) const START: Habits = Habits { boost_disabled: false, error_mode: 0, execution: CONTINUOUS, guarantee: 0 };

    /// 優先度を上げないかどうかを `disabled` にする。
    #[flux_rs::spec(fn(&mut Self, bool))]
    pub(in crate::win) const fn set_boost_disabled(&mut self, disabled: bool) {
        self.boost_disabled = disabled;
    }

    /// 電源の要求 `asked` を受けて、前の要求を返す。
    ///
    /// # 契約
    /// - 拒む: [`EXECUTION_STATES`] の外のビットを含むか、[`CONTINUOUS`] の無い [`AWAY_MODE`] なら `None` (何も変えない)
    /// - 後: 前の要求を返す。`asked` が [`CONTINUOUS`] を含めばそれを覚え、含まなければ変えない @kani(execution_states)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub const fn request(&mut self, asked: u32) -> Option<u32> {
        if asked & !EXECUTION_STATES != 0 || asked & (AWAY_MODE | CONTINUOUS) == AWAY_MODE {
            return None;
        }
        let before = self.execution;
        if asked & CONTINUOUS != 0 {
            self.execution = asked;
        }
        Some(before)
    }

    /// 番地 `stack` のスタックで、保証を少なくとも `asked` バイトにする。
    ///
    /// # 契約
    /// - 拒む: ページに切り上げた大きさが、スタックの大きさから [`GUARANTEE_MARGIN`] を引いた大きさ以上なら偽 (何も変えない)
    /// - 後: 保証は、前の保証とページに切り上げた `asked` の大きい方。真 @kani(stack_guarantees)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, core::ops::Range<u32>) -> bool)]
    pub const fn guarantee(&mut self, asked: u32, stack: core::ops::Range<u32>) -> bool {
        let room = stack.end.wrapping_sub(stack.start);
        let Some(rounded) = asked.checked_next_multiple_of(PAGE) else { return false };
        if rounded >= room.saturating_sub(GUARANTEE_MARGIN) {
            return false;
        }
        if rounded > self.guarantee {
            self.guarantee = rounded;
        }
        true
    }
}

#[cfg(kani)]
mod proofs;
