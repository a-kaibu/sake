//! プロセスの優先度の種類 (kernel32 の `SetPriorityClass`・`GetPriorityClass`)。
//!
//! sake のスレッドの進め方は種類で変わらないので、種類は覚えて答え、プロセスの一覧の写しに見せるだけ。
//!
//! 測った規則 (guest/procthr.golden の priority と background):
//! - 種類のビットを二つ以上渡せば、最も低い種類になる。種類のビットが一つでもあれば、知らないビットは見ない。
//! - 種類の確かめはハンドルの確かめより先。
//! - 背景の処理の始まりと終わりは、その旗だけを渡したときだけ。始めれば種類は NORMAL になる。

use sake_save::Save;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::args::PriorityNumber;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use crate::win::handles::Handle;
use super::Kernel32;
use super::settings::{QUERY_ANY, SET_INFORMATION, Settings, own_process};

/// 優先度の種類の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetPriorityClass", get_priority_class),
    api!(Kernel32, "SetPriorityClass", set_priority_class),
];

/// PROCESS_MODE_BACKGROUND_BEGIN。
const BACKGROUND_BEGIN: u32 = 0x0010_0000;
/// PROCESS_MODE_BACKGROUND_END。
const BACKGROUND_END: u32 = 0x0020_0000;

/// プロセスの優先度の種類 (低い順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Class {
    /// IDLE_PRIORITY_CLASS。
    #[save(1)]
    Idle,
    /// BELOW_NORMAL_PRIORITY_CLASS。
    #[save(2)]
    BelowNormal,
    /// NORMAL_PRIORITY_CLASS。
    #[save(3)]
    Normal,
    /// ABOVE_NORMAL_PRIORITY_CLASS。
    #[save(4)]
    AboveNormal,
    /// HIGH_PRIORITY_CLASS。
    #[save(5)]
    High,
    /// REALTIME_PRIORITY_CLASS。
    #[save(6)]
    Realtime,
}

impl Class {
    /// 全ての種類 (低い順)。
    const ALL: [Class; 6] = [Class::Idle, Class::BelowNormal, Class::Normal, Class::AboveNormal, Class::High, Class::Realtime];

    /// 種類のビット。
    ///
    /// # 契約
    /// - 後: 種類の *_PRIORITY_CLASS の値 (どれも違う一つのビット) @kani(priority_classes)
    ///
    /// 篩型で絞らない: 整数を受け取らず、答えは種類ごとに決まる
    const fn bit(self) -> u32 {
        match self {
            Class::Idle => 0x40,
            Class::BelowNormal => 0x4000,
            Class::Normal => 0x20,
            Class::AboveNormal => 0x8000,
            Class::High => 0x80,
            Class::Realtime => 0x100,
        }
    }

    /// 種類のスレッドの基本の優先度 (プロセスの一覧の写しの pcPriClassBase)。
    ///
    /// # 契約
    /// - 後: 種類の低い順に 4・6・8・10・13・24 @kani(priority_classes) @test(sake::guests procthr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず、答えは種類ごとに決まる
    pub(in crate::win) const fn base(self) -> u32 {
        match self {
            Class::Idle => 4,
            Class::BelowNormal => 6,
            Class::Normal => 8,
            Class::AboveNormal => 10,
            Class::High => 13,
            Class::Realtime => 24,
        }
    }

    /// `bits` の求める種類。
    ///
    /// # 契約
    /// - 拒む: 種類のビットを一つも含まなければ `None` @kani(priority_classes)
    /// - 後: 含むビットの種類のうち最も低いもの @kani(priority_classes) @test(sake::guests procthr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    fn of(bits: u32) -> Option<Class> {
        Class::ALL.into_iter().find(|class| bits & class.bit() != 0)
    }
}

impl Settings {
    /// 種類の値か背景の処理の旗 `asked` を受ける。`elevated` は実時間の優先度を許すか。
    ///
    /// # 契約
    /// - 拒む: 種類でも背景の旗でもない値は ERROR_INVALID_PARAMETER、背景の処理の最中の始まりは ERROR_PROCESS_MODE_ALREADY_BACKGROUND、最中でない終わりは ERROR_PROCESS_MODE_NOT_BACKGROUND (何も変えない)
    /// - 後: 種類の値なら種類がそれになる (`elevated` でなければ REALTIME は HIGH)。背景の始まりなら最中になって種類は NORMAL、終わりなら最中でなくなる @kani(background_modes) @test(sake::guests procthr::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @kani(background_modes)
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    #[flux_rs::spec(fn(&mut Self, u32, bool) -> Result<(), WinError>)]
    fn classify(&mut self, asked: u32, elevated: bool) -> Result<(), WinError> {
        match (asked, self.background) {
            (BACKGROUND_BEGIN, true) => return Err(WinError::PROCESS_MODE_ALREADY_BACKGROUND),
            (BACKGROUND_END, false) => return Err(WinError::PROCESS_MODE_NOT_BACKGROUND),
            (BACKGROUND_BEGIN, false) => (self.background, self.class) = (true, Class::Normal),
            (BACKGROUND_END, true) => self.background = false,
            _ => {
                let class = Class::of(asked).ok_or(WinError::INVALID_PARAMETER)?;
                self.class = if class == Class::Realtime && !elevated { Class::High } else { class };
            }
        }
        Ok(())
    }
}

/// `SetPriorityClass(プロセス, 種類)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: [`Settings::classify`] が受ければ TRUE で最後のエラーは変えない。種類でない値は (使えないハンドルでも) ERROR_INVALID_PARAMETER、使えないハンドルは [`own_process`] のエラー、背景の処理の状態に合わない旗はそのエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, PriorityNumber)) -> Result<Reply, End>)]
fn set_priority_class(ctx: &mut Ctx<'_, '_, Kernel32>, (process, asked): (Handle, PriorityNumber)) -> Result<Reply, End> {
    let elevated = ctx.core().start.elevated;
    if asked.0 != BACKGROUND_BEGIN && asked.0 != BACKGROUND_END && Class::of(asked.0).is_none() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if let Err(error) = own_process(ctx, "SetPriorityClass", process.0, SET_INFORMATION)? {
        return ctx.fail(error, FALSE);
    }
    match ctx.dll_mut().settings.classify(asked.0, elevated) {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// `GetPriorityClass(プロセス)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 種類の値で、最後のエラーは変えない。使えないハンドルは [`own_process`] のエラーで 0 @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn get_priority_class(ctx: &mut Ctx<'_, '_, Kernel32>, (process,): (Handle,)) -> Result<Reply, End> {
    match own_process(ctx, "GetPriorityClass", process.0, QUERY_ANY)? {
        Ok(()) => Ok(Reply::Return(ctx.dll().settings.class.bit())),
        Err(error) => ctx.fail(error, 0),
    }
}

#[cfg(kani)]
mod proofs;
