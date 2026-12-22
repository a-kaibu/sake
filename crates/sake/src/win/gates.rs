//! 境界の入口: import と、互換層がゲストに渡す入口のアドレス。

use super::{GATE_FIRST, GATE_LAST, GATE_SLOT, Windows, api, kernel32, win16, win64};
use super::api::Api;
use crate::end::{End, Unsupported};
use crate::pe::{Import, Symbol};

/// 境界の一つの入口が表すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GateTarget {
    /// スレッドの開始関数からの復帰。
    ThreadReturn,
    /// 手続きの呼び出し ([`super::callback`]) からの復帰。
    CallbackReturn,
    /// 音の出力装置の通知のスレッドの入口 ([`super::winmm::api::service`])。
    WaveService,
    /// マルチメディアの時計のスレッドの入口 ([`super::winmm::timer::service`])。
    TimerService,
    /// DLL の初期化の関数と TLS の関数を呼んでから開始関数へ移る、スレッドの入口。
    Attach,
    /// 実装している関数 (その DLL の表 [`super::api::Dll::tables`] の行)。
    Api(&'static Api),
    /// 実装している COM の方法 ([`super::ole32::com::INTERFACES`] の番号と仮想関数の表の位置)。
    Method(usize, usize),
    /// 実装していない関数。
    Missing { module: String, symbol: String },
    /// 例外ハンドラか未処理の例外の関数からの復帰 ([`super::kernel32::seh`])。
    ExceptionReturn,
    /// 例外のハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    NestedException,
    /// 巻き戻しのハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    NestedUnwind,
    /// スレッドの連なりの底の登録のハンドラ。
    BottomHandler,
    /// 32 ビットの関数から 16 ビットのプログラムへの戻り先 ([`win16`])。
    Segmented,
    /// 16 ビットのプログラムの手続きの、32 ビットの側から呼ぶ入口。
    Procedure(win16::Procedure),
    /// x64 のコードが呼ぶ関数。
    Wide(Box<win64::Wide>),
    /// x64 のコードが呼んだ 32 ビットの関数の戻り先 ([`Windows::resume_wide`])。
    WideReturn,
}

/// 境界の入口の表の `index` 番目のアドレス。
///
/// # 契約
/// - 拒む: 境界の範囲を超えれば `None`
/// - 後: GATE_FIRST から GATE_SLOT ごとに並べた `index` 番目のアドレス @test(sake::guests sse::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize) -> Option<u32>)]
fn gate_at(index: usize) -> Option<u32> {
    let offset = u32::try_from(index).ok()?.checked_mul(GATE_SLOT)?;
    GATE_FIRST.checked_add(offset).filter(|addr| *addr <= GATE_LAST)
}

impl Windows {
    /// 境界の番地 `addr` の入口。
    ///
    /// # 契約
    /// - 拒む: どの入口でもない番地なら `None`
    /// - 後: その番地の入口 @test(a_built_program_calls_functions_in_order)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&GateTarget>)]
    pub(super) fn target_at(&self, addr: u32) -> Option<&GateTarget> {
        let offset = addr.wrapping_sub(GATE_FIRST);
        if !offset.is_multiple_of(GATE_SLOT) {
            return None;
        }
        usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.core.gates.get(index))
    }

    /// import を、読み込んだ DLL の export か境界の入口へ結びつけ、そのアドレスを返す。
    ///
    /// # 契約
    /// - 拒む: 隣の DLL に無い export、境界の入口が尽きれば `End`
    /// - 後: 隣の DLL の import はその export のアドレス。他は互換層の表を覚え、境界の入口のアドレス
    /// - 変える: self
    /// - 失敗: 変えうる self — 表を覚えた後で入口が尽きる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Result<u32, End>)]
    pub(super) fn bind(&mut self, import: &Import) -> Result<u32, End> {
        if let Some(addr) = self.guest_entry(&import.module, &import.symbol)? {
            return Ok(addr);
        }
        if self.beside_exe(&import.module) {
            return self.export(&import.module, &import.symbol);
        }
        self.imported_table(&import.module);
        self.host_gate(import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// import を互換層の関数の境界の入口へ結びつけ、そのアドレスを返す。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `None`
    /// - 後: 互換層の表にあればその関数、無ければ扱わない関数の入口 (同じ相手は同じ入口) のアドレス
    /// - 変える: self.core
    /// - 失敗: 変えうる self.core — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Option<u32>)]
    pub(super) fn host_gate(&mut self, import: &Import) -> Option<u32> {
        let target = match api::Dll::named(&import.module).and_then(|dll| api::find_symbol(dll, &import.symbol)) {
            Some(spec) => GateTarget::Api(spec),
            None => GateTarget::Missing {
                module: import.module.as_ref().to_owned(),
                symbol: match &import.symbol {
                    Symbol::Name(name) => name.clone(),
                    Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
                },
            },
        };
        self.gate_address(target)
    }

    /// 既にある境界の入口 `target` のアドレス (作らない)。
    ///
    /// # 契約
    /// - 拒む: 入口が無いか境界の範囲を超えれば `None`
    /// - 後: `target` の入口のアドレス @test(sake::guests sse::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &GateTarget) -> Option<u32>)]
    pub(super) fn gate_of(&self, target: &GateTarget) -> Option<u32> {
        gate_at(self.core.gates.iter().position(|gate| gate == target)?)
    }

    /// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 入口が境界の範囲を超えれば `None`
    /// - 後: `target` の入口 (無ければ足す) のアドレス
    /// - 変える: self.core
    /// - 失敗: 変えうる self.core — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, GateTarget) -> Option<u32>)]
    pub(super) fn gate_address(&mut self, target: GateTarget) -> Option<u32> {
        if let Some(addr) = self.gate_of(&target) {
            return Some(addr);
        }
        self.core.gates.push(target);
        gate_at(self.core.gates.len().checked_sub(1)?)
    }

    /// 通知のスレッドの入口のアドレス (境界の入口 2)。
    ///
    /// # 契約
    /// - 後: 通知のスレッドの入口 (境界の入口 2) のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    pub(super) const fn wave_service_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(2))
    }

    /// 例外ハンドラからの復帰の入口のアドレス (境界の入口 4)。
    ///
    /// # 契約
    /// - 後: 境界の入口 4 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    pub(super) const fn exception_return_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(4))
    }

    /// 入れ子の登録のハンドラの入口のアドレス (例外は境界の入口 5、巻き戻しは 6)。
    ///
    /// # 契約
    /// - 後: 例外の入れ子なら入口 5、巻き戻しの入れ子なら入口 6 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(kernel32::seh::Nested) -> u32)]
    pub(super) const fn nested_gate(nested: kernel32::seh::Nested) -> u32 {
        let index = match nested {
            kernel32::seh::Nested::Exception => 5,
            kernel32::seh::Nested::Unwind => 6,
        };
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(index))
    }

    /// スレッドの連なりの底の登録のハンドラの入口のアドレス (境界の入口 7)。
    ///
    /// # 契約
    /// - 後: 境界の入口 7 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    pub(super) const fn bottom_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(7))
    }

    /// `addr` が入れ子の登録のハンドラの入口なら、その種類。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 入口 5 なら例外、入口 6 なら巻き戻しの入れ子。他は `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(u32) -> Option<kernel32::seh::Nested>)]
    pub(super) fn nested_of(addr: u32) -> Option<kernel32::seh::Nested> {
        [kernel32::seh::Nested::Exception, kernel32::seh::Nested::Unwind].into_iter().find(|nested| Self::nested_gate(*nested) == addr)
    }

    /// 知らせの入口のアドレス (境界の入口 3)。
    ///
    /// # 契約
    /// - 後: 知らせの入口 (境界の入口 3) のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    pub(super) const fn attach_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(3))
    }
}
