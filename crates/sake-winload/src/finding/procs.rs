//! `GetProcAddress`: モジュールの export の番地を引く。
//!
//! 実行ファイルとゲストの DLL は像の export の表を引く。表の DLL は、Windows の DLL が export する名前 (guest/exports*.golden) なら
//! 関数の入口か、呼ばれたら止まる入口を返し、export しない名前は NULL と ERROR_PROC_NOT_FOUND (guest/dynamic.golden)。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Word as Halves;
use sake_kernel32_core::ledger::names::module_stem;
use sake_pe::Symbol;
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::word::Word;

use crate::loading::calls::Request;
use crate::loading::{Errand, Loading, Next, Turn, done, read_text, refused};

/// Windows の DLL の一つの序数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exported {
    /// 名前のある入口。
    Named(&'static str),
    /// 序数だけの入口。
    Nameless,
    /// 入口が無い。
    Absent,
}

/// 読み込んだモジュールの入口。
pub trait Exports {
    /// 実行ファイルの export `symbol` の番地。無ければ `None`。転送なら転送先を引く。
    ///
    /// # Errors
    ///
    /// 転送先を引けなければ止まる。
    fn exe_export(&mut self, symbol: &Symbol) -> Result<Option<u32>, Halt>;
    /// 読み込んだゲストの DLL `name` の export `symbol` の番地。無ければ `None`。転送なら転送先を引く。
    ///
    /// # Errors
    ///
    /// 読み込んでいないか、転送先を引けなければ止まる。
    fn placed_export(&mut self, name: &str, symbol: &Symbol) -> Result<Option<u32>, Halt>;
    /// 表の DLL `stem` の `symbol` が 32 ビットのゲストの中で動く関数なら、その番地。
    ///
    /// # Errors
    ///
    /// その関数を持つ DLL を置いていなければ止まる。
    fn guest_entry(&mut self, stem: &str, symbol: &Symbol) -> Result<Option<u32>, Halt>;
    /// x64 のプログラムが表の DLL `stem` の `name` を呼ぶ番地。
    ///
    /// # Errors
    ///
    /// 入口が尽きれば止まる。
    fn wide_entry(&mut self, stem: &str, name: &str) -> Result<u32, Halt>;
    /// 32 ビットのプログラムが表の DLL `stem` の `symbol` を呼ぶ番地。関数が無ければ、呼ばれたら止まる入口。
    ///
    /// # Errors
    ///
    /// 入口が尽きれば止まる。
    fn gate(&mut self, stem: &str, symbol: &Symbol) -> Result<u32, Halt>;
    /// 表の DLL `stem` に、序数 `ordinal` だけで呼ぶ関数が在るか。
    fn numbered(&self, stem: &str, ordinal: u16) -> bool;
    /// 表の DLL `stem` の序数 `ordinal` の関数を呼ぶ名前。名前を知らなければ `#序数`。
    fn number_name(&self, stem: &str, ordinal: u16) -> String;
    /// Windows の DLL `stem` が `name` を export するか。測っていなければ `None`。
    fn exported(&self, stem: &str, name: &str) -> Option<bool>;
    /// Windows の x64 の DLL `stem` が `name` を export するか。測っていなければ `None`。
    fn exported_wide(&self, stem: &str, name: &str) -> Option<bool>;
    /// Windows の DLL `stem` の序数 `ordinal`。測っていなければ `None`。
    fn by_ordinal(&self, stem: &str, ordinal: u16) -> Option<Exported>;
}

/// 版 5.82 の comctl32 が export しない、引いた入口。コモンコントロール版 6 は 5.82 に無い関数 (TaskDialogIndirect など) も export する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Unlisted {
    /// 名前。
    Name,
    /// 序数。
    Ordinal,
    /// x64 のプログラムの引いた序数。
    Wide(u16),
}

/// `GetProcAddress(モジュール, 名前か序数)`。NULL のハンドルも実行ファイルとして引く (guest/dynamic.golden の exe.null)。
#[derive(Debug)]
pub struct GetProcAddress;

impl Request for GetProcAddress {
    type Args = (Hinstance, Va);

    fn request(loads: &mut dyn Loading, (handle, name): (Hinstance, Va)) -> Turn {
        // 上位の 16 ビットが 0 なら序数。
        let symbol = match u16::try_from(name.get()) {
            Ok(ordinal) if Halves(name.get()).high() == 0 => Symbol::Ordinal(ordinal),
            Ok(_) | Err(_) => Symbol::Name(read_text(loads, name, Encoding::Ansi)?),
        };
        if handle.0 == 0 || handle == loads.exe().base {
            return done(match loads.exe_export(&symbol)? {
                Some(at) => Answer::new(at),
                None => missing(&symbol),
            });
        }
        let wide = loads.word() == Word::Wide;
        let Some(loaded) = loads.placed_at(handle) else {
            let ledger = loads.ledger();
            let present = ledger.after(loads.deeds());
            let stem = ledger.named(handle).filter(|stem| present.has(stem) || present.companion(stem)).map(str::to_owned);
            return match stem {
                Some(stem) => table(loads, &stem, symbol, wide),
                None => done(Answer::fail(WinError::MOD_NOT_FOUND, 0)),
            };
        };
        // x64 のプロセスでは、x64 の DLL (プログラムの DLL と msvcrt.dll) の export はそのまま引ける。32 ビットの版の DLL の番地は渡さない。
        let (module, callable) = (loaded.name.clone(), loaded.wide == wide);
        if callable && let Some(at) = loads.placed_export(&module, &symbol)? {
            return done(Answer::new(at));
        }
        // ゲストの DLL が Windows の表の DLL (kernelbase.dll) なら、ゲストに無い関数は表の DLL として引く
        // (guest/loadexw.golden の kernelbase の FlsAlloc など)。
        let stem = module_stem(&module);
        if loads.ledger().after(loads.deeds()).has(stem) { table(loads, stem, symbol, wide) } else { done(missing(&symbol)) }
    }
}

/// export の表に無い名前か序数の答え: 名前は ERROR_PROC_NOT_FOUND、序数は ERROR_INVALID_ORDINAL
/// (guest/dynamic.golden の exe.missing と exe.ordinal.outside)。
const fn missing(symbol: &Symbol) -> Answer {
    match symbol {
        Symbol::Name(_) => NO_NAME,
        Symbol::Ordinal(_) => NO_ORDINAL,
    }
}

/// export しない名前の答え (ERROR_PROC_NOT_FOUND)。
const NO_NAME: Answer = Answer::fail(WinError::code::<127>(), 0);

/// export しない序数の答え (ERROR_INVALID_ORDINAL)。
const NO_ORDINAL: Answer = Answer::fail(WinError::code::<182>(), 0);

/// 表の DLL `stem` の `symbol`。
fn table(loads: &mut dyn Loading, stem: &str, symbol: Symbol, wide: bool) -> Turn {
    if wide {
        return match symbol {
            Symbol::Name(name) => wide_name(loads, stem, &name),
            Symbol::Ordinal(ordinal) => wide_ordinal(loads, stem, ordinal),
        };
    }
    if let Some(at) = loads.guest_entry(stem, &symbol)? {
        return done(Answer::new(at));
    }
    match symbol {
        Symbol::Name(name) => narrow_name(loads, stem, name),
        Symbol::Ordinal(ordinal) => narrow_ordinal(loads, stem, ordinal),
    }
}

/// 32 ビットのプログラムの引いた、表の DLL `stem` の序数 `ordinal`。名前のある序数は、同じ入口のその名前にする (名前と序数で同じ番地になる)。
fn narrow_ordinal(loads: &mut dyn Loading, stem: &str, ordinal: u16) -> Turn {
    let listed = loads.by_ordinal(stem, ordinal);
    if let Some(Exported::Named(name)) = listed {
        return narrow_name(loads, stem, name.to_owned());
    }
    if listed == Some(Exported::Nameless) || loads.numbered(stem, ordinal) {
        return gate(loads, stem, &Symbol::Ordinal(ordinal));
    }
    if listed.is_none() {
        return Err(refused(Kernel32Case::OrdinalNotInBuiltinTable));
    }
    unlisted(stem, Unlisted::Ordinal)
}

/// 32 ビットのプログラムの引いた、表の DLL `stem` の名前 `name`。
fn narrow_name(loads: &mut dyn Loading, stem: &str, name: String) -> Turn {
    match loads.exported(stem, &name) {
        Some(true) => gate(loads, stem, &Symbol::Name(name)),
        Some(false) => unlisted(stem, Unlisted::Name),
        None => Err(refused(Kernel32Case::ExportsUnmeasured)),
    }
}

/// x64 のプログラムの引いた、表の DLL `stem` の名前 `name`。
fn wide_name(loads: &mut dyn Loading, stem: &str, name: &str) -> Turn {
    match loads.exported_wide(stem, name) {
        Some(true) => wide_gate(loads, stem, name),
        Some(false) => done(NO_NAME),
        None => Err(refused(Kernel32Case::ExportsUnmeasured)),
    }
}

/// x64 のプログラムの引いた、表の DLL `stem` の序数 `ordinal`。名前の無い序数の有る無しは x64 でも同じ (guest/x64proc.golden の ordinal.*)。
fn wide_ordinal(loads: &mut dyn Loading, stem: &str, ordinal: u16) -> Turn {
    match loads.by_ordinal(stem, ordinal) {
        Some(Exported::Named(name)) if loads.exported_wide(stem, name) == Some(true) => wide_gate(loads, stem, name),
        Some(Exported::Nameless) => wide_number(loads, stem, ordinal),
        Some(Exported::Absent) => unlisted(stem, Unlisted::Wide(ordinal)),
        Some(Exported::Named(_)) | None => Err(refused(Kernel32Case::OrdinalNotInBuiltinTable)),
    }
}

/// 名前の無い序数の、x64 から呼べる入口。
fn wide_number(loads: &mut dyn Loading, stem: &str, ordinal: u16) -> Turn {
    let name = loads.number_name(stem, ordinal);
    wide_gate(loads, stem, &name)
}

/// 32 ビットのプログラムの呼ぶ入口を答える。
fn gate(loads: &mut dyn Loading, stem: &str, symbol: &Symbol) -> Turn {
    let error = resolved(loads, stem);
    let at = loads.gate(stem, symbol)?;
    done(Answer { error, ..Answer::new(at) })
}

/// x64 のプログラムの呼ぶ入口を答える。
fn wide_gate(loads: &mut dyn Loading, stem: &str, name: &str) -> Turn {
    let error = resolved(loads, stem);
    let at = loads.wide_entry(stem, name)?;
    done(Answer { error, ..Answer::new(at) })
}

/// 表の DLL `stem` の名前を引き当てたことを覚える。回送先を読み込んで変わるなら、最後のエラー (guest/loadfwd.golden)。
fn resolved(loads: &mut dyn Loading, stem: &str) -> Option<WinError> {
    let deeds = loads.deeds();
    loads.ledger_mut().resolve(stem, deeds)
}

/// Windows の版 5.82 の表に無い入口。comctl32 は、実行ファイルの求める版を調べてから答える。
fn unlisted(stem: &str, sought: Unlisted) -> Turn {
    if stem == COMCTL32 {
        return Ok(Step::Ask(Errand::Controls, Next::Unlisted(sought)));
    }
    done(unlisted_answer(sought))
}

/// 版を調べる DLL。
const COMCTL32: &str = "comctl32";

/// 無い入口の答え。
const fn unlisted_answer(sought: Unlisted) -> Answer {
    match sought {
        Unlisted::Name => NO_NAME,
        Unlisted::Ordinal | Unlisted::Wide(_) => NO_ORDINAL,
    }
}

/// 実行ファイルの求めるコモンコントロールの版が分かった。版 6 の 32 ビットの export は測っていない。
pub(crate) fn versioned(loads: &mut dyn Loading, sought: Unlisted, version6: Option<bool>) -> Turn {
    match (version6, sought) {
        (Some(false), _) => done(unlisted_answer(sought)),
        (Some(true), Unlisted::Wide(ordinal)) => wide_number(loads, COMCTL32, ordinal),
        (Some(true) | None, Unlisted::Name) => Err(refused(Kernel32Case::ExportsUnmeasured)),
        (Some(true), Unlisted::Ordinal) | (None, Unlisted::Ordinal | Unlisted::Wide(_)) => Err(refused(Kernel32Case::OrdinalNotInBuiltinTable)),
    }
}
