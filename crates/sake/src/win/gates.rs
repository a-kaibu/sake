//! 境界の入口: import と、互換層がゲストに渡す入口のアドレス。

use sake_save::Save;
use super::{GATE_FIRST, GATE_LAST, GATE_SLOT, Windows, api, kernel32, state, userland, win16, win64};
use super::api::{Api, Dll};
use crate::end::{End, Unsupported};
use crate::pe::{Import, Symbol};

/// 境界の一つの入口が表すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum GateTarget {
    /// スレッドの開始関数からの復帰。
    #[save(1)]
    ThreadReturn,
    /// 手続きの呼び出し ([`super::callback`]) からの復帰。
    #[save(2)]
    CallbackReturn,
    /// 音の出力装置の通知のスレッドの入口 ([`super::leaf::Hooks::serve`])。
    #[save(3)]
    WaveService,
    /// マルチメディアの時計のスレッドの入口 ([`super::leaf::Hooks::serve`])。
    #[save(4)]
    TimerService,
    /// DLL の初期化の関数と TLS の関数を呼んでから開始関数へ移る、スレッドの入口。
    #[save(5)]
    Attach,
    /// 実装している関数 (その DLL の表 [`super::leaf::Shelf::tables`] の行)。
    #[save(6)]
    Api(#[save(1)] &'static Api),
    /// 実装している COM の方法 (インターフェイスと、仮想関数の表の位置)。
    #[save(7)]
    Method(#[save(1)] &'static super::ole32::com::Interface, #[save(2)] usize),
    /// 実装していない関数。
    #[save(8)]
    Missing {
        /// 関数の属する DLL。
        #[save(1)]
        module: String,
        /// 名前か序数。
        #[save(2)]
        symbol: String,
    },
    /// 例外ハンドラか未処理の例外の関数からの復帰 ([`super::kernel32::seh`])。
    #[save(9)]
    ExceptionReturn,
    /// 例外のハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    #[save(10)]
    NestedException,
    /// 巻き戻しのハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    #[save(11)]
    NestedUnwind,
    /// スレッドの連なりの底の登録のハンドラ。
    #[save(12)]
    BottomHandler,
    /// 32 ビットの関数から 16 ビットのプログラムへの戻り先 ([`win16`])。
    #[save(13)]
    Segmented,
    /// 16 ビットのプログラムの手続きの、32 ビットの側から呼ぶ入口。
    #[save(14)]
    Procedure(#[save(1)] win16::Procedure),
    /// x64 のコードが呼ぶ関数。
    #[save(15)]
    Wide(#[save(1)] Box<win64::Wide>),
    /// x64 のコードが呼んだ 32 ビットの関数の戻り先 ([`Windows::resume_wide`])。
    #[save(16)]
    WideReturn,
    /// x64 のコードが呼ぶ巻き戻しの口。
    #[save(17)]
    Unwinder(#[save(1)] win64::Primitive),
    /// 呼び返しを呼ぶ関数が例外を受け止める登録のハンドラ ([`super::kernel32::seh`])。
    #[save(18)]
    GuardHandler,
    /// x64 のコードが呼ぶ、両方の幅の引数を受ける関数 ([`super::portable`])。
    #[save(19)]
    PortableImport(#[save(1)] &'static Api),
    /// [`GateTarget::PortableImport`] が、引数を置いた 32 ビットのスタックから呼ぶ入口。
    #[save(20)]
    PortableFrame(#[save(1)] &'static Api),
}

/// 境界の入口の表の `index` 番目のアドレス。
///
/// # 契約
/// - 拒む: 境界の範囲を超えれば `None`
/// - 後: GATE_FIRST から GATE_SLOT ごとに並べた `index` 番目のアドレス @test(sake::guests sse::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
    pub(super) fn target_at(&self, addr: u32) -> Option<&GateTarget> {
        let offset = addr.wrapping_sub(GATE_FIRST);
        if !offset.is_multiple_of(GATE_SLOT) {
            return None;
        }
        usize::try_from(offset / GATE_SLOT).ok().and_then(|index| self.core.gates.get(index))
    }

    /// import を、読み込んだ DLL の export か境界の入口へ結びつけ、そのアドレスを返す。
    #[flux_rs::spec(fn(&mut Self, &Import) -> Result<u32, End>)]
    pub(super) fn bind(&mut self, import: &Import) -> Result<u32, End> {
        if let Some(host) = kernel32::dynamic::apiset_host(&import.module) {
            return self.bind_apiset(host, import);
        }
        if let Some(addr) = self.guest_entry(&import.module, &import.symbol)? {
            return Ok(addr);
        }
        if self.beside_exe(&import.module) {
            return self.export(&import.module, &import.symbol);
        }
        self.imported_table(&import.module);
        self.host_gate(import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// API の集まりの名前の import を、行き先 `host` の export へ結びつける。kernelbase の行き先は、sake のゲストの kernelbase.dll に
    /// ある関数はその export、他は kernel32 の関数 (Windows では同じ関数が両方にある)。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きるか、export を引けなければ `End`
    /// - 後: 行き先の関数のアドレス @test(sake::guests apisetimport::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &str, &Import) -> Result<u32, End>)]
    fn bind_apiset(&mut self, host: &str, import: &Import) -> Result<u32, End> {
        let host = if host == "kernelbase" {
            if let Some(addr) = self.find_export(userland::USERLAND, &import.symbol)? {
                return Ok(addr);
            }
            "kernel32"
        } else {
            host
        };
        let import = Import { module: [host, ".dll"].concat().into(), symbol: import.symbol.clone(), slot: import.slot };
        self.bind(&import)
    }

    /// import を互換層の関数の境界の入口へ結びつけ、そのアドレスを返す。入口が尽きたら `None`。
    #[flux_rs::spec(fn(&mut Self, &Import) -> Option<u32>)]
    pub(super) fn host_gate(&mut self, import: &Import) -> Option<u32> {
        let target = match api::Dll::named(&import.module).and_then(|dll| self.core.leaves.find_symbol(dll, &import.symbol)) {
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
    pub(super) fn gate_of(&self, target: &GateTarget) -> Option<u32> {
        gate_at(self.core.gates.iter().position(|gate| gate == target)?)
    }

    /// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
    #[flux_rs::spec(fn(&mut Self, GateTarget) -> Option<u32>)]
    pub(super) fn gate_address(&mut self, target: GateTarget) -> Option<u32> {
        if let Some(addr) = self.gate_of(&target) {
            return Some(addr);
        }
        self.core.gates.push(target);
        gate_at(self.core.gates.len().checked_sub(1)?)
    }

    /// マルチメディアの時計のスレッドの入口のアドレス。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きたら `Unsupported`
    /// - 後: 時計の入口 (初めてなら作る) @test(sake::guests mmtimer::the_default_host_matches_windows)
    /// - 変える: self
    pub fn timer_service_gate(&mut self) -> Result<u32, End> {
        self.gate_address(GateTarget::TimerService).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// DLL `dll` の関数 `name` の、ゲストから呼べる入口のアドレス。
    ///
    /// # 契約
    /// - 拒む: 実装していない関数か、入口が尽きたら `End`
    /// - 後: 関数の入口 (初めてなら作る) @test(sake::guests mmiofile::the_default_host_matches_windows)
    /// - 変える: self
    pub fn api_gate(&mut self, dll: Dll, name: &str) -> Result<u32, End> {
        let api = self.core.leaves.find(dll, name).ok_or(state("入口を求めた関数が無い"))?;
        self.gate_address(GateTarget::Api(api)).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 実装していない関数 `symbol` (DLL `module` の) の入口のアドレス。ゲストが呼べば、その名前で止まる。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きたら `Unsupported`
    /// - 後: 名前の入口 (初めてなら作る) @test(sake::guests mmioproc::the_default_host_matches_windows)
    /// - 変える: self
    pub fn missing_gate(&mut self, module: &str, symbol: &str) -> Result<u32, End> {
        self.gate_address(GateTarget::Missing { module: module.to_owned(), symbol: symbol.to_owned() }).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// 通知のスレッドの入口のアドレス (境界の入口 2)。
    #[must_use]
    pub const fn wave_service_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(2))
    }

    /// 例外ハンドラからの復帰の入口のアドレス (境界の入口 4)。
    pub(super) const fn exception_return_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(4))
    }

    /// 入れ子の登録のハンドラの入口のアドレス (例外は境界の入口 5、巻き戻しは 6)。
    pub(super) const fn nested_gate(nested: kernel32::seh::Nested) -> u32 {
        let index = match nested {
            kernel32::seh::Nested::Exception => 5,
            kernel32::seh::Nested::Unwind => 6,
        };
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(index))
    }

    /// スレッドの連なりの底の登録のハンドラの入口のアドレス (境界の入口 7)。
    pub(super) const fn bottom_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(7))
    }

    /// `addr` が呼び返しの例外を受け止める登録のハンドラの入口か。
    pub(super) fn is_guard(&self, addr: u32) -> bool {
        matches!(self.target_at(addr), Some(GateTarget::GuardHandler))
    }

    /// `addr` が入れ子の登録のハンドラの入口なら、その種類。
    pub(super) fn nested_of(addr: u32) -> Option<kernel32::seh::Nested> {
        [kernel32::seh::Nested::Exception, kernel32::seh::Nested::Unwind].into_iter().find(|nested| Self::nested_gate(*nested) == addr)
    }

    /// 知らせの入口のアドレス (境界の入口 3)。
    pub(super) const fn attach_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(3))
    }
}
