//! サービスの設定と記述子の関数。開けるサービスが無いので、どれもハンドルの誤りになる (guest/svcconfig.golden)。

use sake_winapi::args::{Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Controlling, case, no_service};
use crate::cases::ServiceCase;

/// `QueryServiceConfigA` と `QueryServiceConfigW(サービス, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_config(_: Controlling<'_>, _: (Handle, Ptr, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `QueryServiceConfig2W(サービス, 区分, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_detail(_: Controlling<'_>, _: (Handle, Number, Ptr, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `QueryServiceObjectSecurity(サービス, 区分, 記述子, 大きさ, 要る大きさ)`。サービスは開けないので、受けるのはマネージャー。
///
/// # 契約
/// - 拒む: 記述子を読めるアクセスで開いたマネージャー (中身を測っていない)
/// - 後: 他のマネージャーは `ERROR_ACCESS_DENIED`、マネージャーでないハンドルは `ERROR_INVALID_HANDLE`。何も書かない
///   @test(prop_only_a_manager_has_a_descriptor)
///
/// # Errors
/// 読めるマネージャー。
pub fn query_service_object_security(state: Controlling<'_>, (handle, ..): (Handle, Number, Handle, Number, Va)) -> Result<Answer, Halt> {
    if !state.services.managers.is_open(handle.0) {
        return Ok(no_service());
    }
    if state.services.readers.contains(&handle.0) {
        return Err(case(ServiceCase::ManagerDescriptor));
    }
    Ok(Answer::fail(WinError::ACCESS_DENIED, 0))
}

/// `SetServiceObjectSecurity(サービス, 区分, 記述子)`。昇格していない利用者のマネージャーは記述子を変えられない。
///
/// # 契約
/// - 拒む: 読めない記述子
/// - 後: マネージャーでないハンドルは `ERROR_INVALID_HANDLE`。版が 1 でない記述子は `ERROR_INVALID_PARAMETER`、他は
///   `ERROR_ACCESS_DENIED` @test(prop_only_a_manager_has_a_descriptor)
///
/// # Errors
/// 読めない記述子。
pub fn set_service_object_security(state: Controlling<'_>, (handle, _, descriptor): (Handle, Number, Handle)) -> Result<Answer, Halt> {
    if !state.services.managers.is_open(handle.0) {
        return Ok(no_service());
    }
    let mut guest = state.guest;
    let [revision] = refuse_fault(guest.read::<1>(Va::new(descriptor.0)), ServiceCase::ManagerDescriptor)?;
    let error = if revision == 1 { WinError::ACCESS_DENIED } else { WinError::INVALID_PARAMETER };
    Ok(Answer::fail(error, 0))
}

/// `ChangeServiceConfig` の引数: サービス、型、起動、誤りの扱い、パス、組、札、依存、利用者、パスワード、表示の名前。
pub type Changed = (Handle, Number, Number, Number, Va, Va, Va, Va, Va, Va, Va);

/// `ChangeServiceConfigA` と `ChangeServiceConfigW`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn change_service_config(_: Controlling<'_>, _: Changed) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `ChangeServiceConfig2A` と `ChangeServiceConfig2W(サービス, 区分, 中身)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn change_service_detail(_: Controlling<'_>, _: (Handle, Number, Ptr)) -> Result<Answer, Halt> {
    Ok(no_service())
}
