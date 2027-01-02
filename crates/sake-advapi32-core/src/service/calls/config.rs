//! サービスの設定と記述子の関数。開けるサービスが無いので、どれもハンドルの誤りになる (guest/svcconfig.golden)。

use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Controlling, no_service};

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

/// `QueryServiceObjectSecurity(サービス, 区分, 記述子, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` で、何も書かない @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn query_service_object_security(_: Controlling<'_>, _: (Handle, Number, Handle, Number, Va)) -> Result<Answer, Halt> {
    Ok(no_service())
}

/// `SetServiceObjectSecurity(サービス, 区分, 記述子)`。
///
/// # 契約
/// - 後: 0 と `ERROR_INVALID_HANDLE` @test(prop_configuration_functions_take_no_handle)
///
/// # Errors
/// なし。
pub const fn set_service_object_security(_: Controlling<'_>, _: (Handle, Number, Handle)) -> Result<Answer, Halt> {
    Ok(no_service())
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
