//! SetICMMode: DC の色の管理の状態の移り変わり (Windows 実機 guest/dcattr.golden と guest/colorspw.golden)。

use sake_winapi::args::{Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::colorspace::Transform;
use crate::dc::Hgdi;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// TRUE。
const TRUE: u32 = 1;
/// ICM_OFF。
pub const ICM_OFF: u32 = 1;
/// ICM_ON。
pub const ICM_ON: u32 = 2;
/// ICM_QUERY と ICM_DONE_OUTSIDEDC。
const ICM_QUERY: u32 = 3;
const ICM_OUTSIDE: u32 = 4;

/// DC の色の管理の状態。
pub trait Management {
    /// DC の色の管理の状態と、選んでいる色空間。DC でなければ `None`。
    fn mode(&self, dc: Hgdi) -> Option<(u32, Hgdi)>;

    /// 色空間 `space` を選んでいる DC `dc` を ON にするときの様子。
    fn managed_on(&self, dc: Hgdi, space: Hgdi) -> Managed;

    /// DC の色の管理の状態を替える。
    fn set_mode(&mut self, dc: Hgdi, mode: u32);

    /// DC が色の管理の変換を持つかを覚える。
    fn keep_transform(&mut self, dc: Hgdi, kept: bool);

    /// sRGB のプロファイルの名前を求めたことにする。プロセスで初めてなら真。
    fn first_profile_name(&mut self) -> bool;
}

/// SetICMMode(ICM_ON) の前の DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Managed {
    /// DIB セクションを選んでいる DC (色の管理は働かない)。
    Section,
    /// 一度 ON にできた DC。
    Before,
    /// 初めて ON にする DC の、選んでいる色空間の変換の作り方。
    First(Transform),
}

/// 最後のエラーの変わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IcmError {
    /// 変えない。
    Keep,
    /// 値を書く。
    Set(WinError),
    /// sRGB のプロファイルの名前を求める (初めて求めたなら 2 (ERROR_FILE_NOT_FOUND))。
    Name,
}

/// SetICMMode の答え: 次の状態、返す値、最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct IcmStep {
    /// 次の状態。
    next: u32,
    /// 返す値。
    answer: u32,
    /// 最後のエラー。
    error: IcmError,
}

/// 状態 `current` の DC への SetICMMode(`mode`)。`managed` は ON にするときの DC の様子。
///
/// # 契約
/// - 拒む: ON にする DC の色空間の変換が `Unmeasured` なら `None`
/// - 後: ICM_QUERY は状態を返して変えない。OFF と DONE_OUTSIDEDC はその状態にして TRUE。ON は、既に ON なら何も変えずに TRUE。ON でなければ、一度 ON にできた DC ならエラーを変えずに TRUE、初めてなら色空間の変換の作り方どおりの最後のエラーで TRUE (作れなければ OFF にして 0)、DIB セクションの DC なら OFF にして 0。他の値は変えずに ERROR_INVALID_PARAMETER で 0 @kani(gdi_icm_step) @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
#[must_use]
const fn icm_step(current: u32, managed: Managed, mode: u32) -> Option<IcmStep> {
    Some(match mode {
        ICM_QUERY => IcmStep { next: current, answer: current, error: IcmError::Keep },
        ICM_OFF | ICM_OUTSIDE => IcmStep { next: mode, answer: TRUE, error: IcmError::Keep },
        ICM_ON if current == ICM_ON => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Keep },
        ICM_ON => match managed {
            Managed::Section => IcmStep { next: ICM_OFF, answer: 0, error: IcmError::Name },
            Managed::First(Transform::Invalid) => IcmStep { next: ICM_OFF, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) },
            Managed::Before => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Keep },
            Managed::First(Transform::Ready) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Set(WinError::SUCCESS) },
            Managed::First(Transform::Named) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Name },
            Managed::First(Transform::Denied) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Set(WinError::ACCESS_DENIED) },
            Managed::First(Transform::Unmeasured) => return None,
        },
        _ => IcmStep { next: current, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) },
    })
}

/// `SetICMMode`: DC の色の管理の状態を [`icm_step`] のとおりにして返す。NULL は ERROR_INVALID_HANDLE、他の DC で
/// ないハンドルは ERROR_INVALID_PARAMETER で 0。
///
/// # Errors
///
/// 初めて ON にする DC の、端点とガンマの一部だけが 0 の色空間 (Windows で測っていない)。
pub fn set_icm_mode(dcs: &mut dyn Management, (dc, mode): (Hdc, Number)) -> Result<Answer, Halt> {
    let handle = Hgdi(dc.0);
    let Some((current, space)) = dcs.mode(handle) else {
        let error = if dc.0 == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER };
        return Ok(Answer::fail(error, 0));
    };
    let step = icm_step(current, dcs.managed_on(handle, space), mode.0).ok_or(Halt::Refused(Gdi32Case::PartlyCalibrated.into()))?;
    dcs.set_mode(handle, step.next);
    if mode.0 == ICM_ON {
        // ON にできなかった DC は変換を失い、次に ON にするとき作り直す (guest/dcattr.golden の managed.device)。
        dcs.keep_transform(handle, step.next == ICM_ON);
    }
    Ok(match step.error {
        IcmError::Keep => Answer::new(step.answer),
        IcmError::Set(error) => {
            // 標準の色空間の変換も sRGB のプロファイルの名前を求める (guest/gdifault.golden の icm.section)。
            if error == WinError::SUCCESS {
                dcs.first_profile_name();
            }
            Answer::fail(error, step.answer)
        }
        IcmError::Name => {
            if dcs.first_profile_name() {
                Answer::fail(WinError::FILE_NOT_FOUND, step.answer)
            } else {
                Answer::new(step.answer)
            }
        }
    })
}
