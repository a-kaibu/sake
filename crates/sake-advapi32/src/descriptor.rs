//! セキュリティ記述子の関数。処理は [`sake_advapi32_core::descriptor`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::word::Word;
use sake_advapi32_core::descriptor::calls::{
    Described, get_security_descriptor_control, get_security_descriptor_dacl, get_security_descriptor_group, get_security_descriptor_owner, initialize_security_descriptor,
    set_security_descriptor_dacl, set_security_descriptor_group, set_security_descriptor_owner, set_security_descriptor_sacl,
};
use sake_advapi32_core::descriptor::measure::{get_security_descriptor_length, is_valid_security_descriptor};

use crate::Advapi32;
use crate::sid::guest;

/// セキュリティ記述子の関数。
pub static APIS: [Api; 11] = [
    api!(Advapi32, "GetSecurityDescriptorControl", pure(described) get_security_descriptor_control),
    api!(Advapi32, "GetSecurityDescriptorDacl", pure(described) get_security_descriptor_dacl),
    api!(Advapi32, "GetSecurityDescriptorGroup", pure(described) get_security_descriptor_group),
    api!(Advapi32, "GetSecurityDescriptorLength", pure(described) get_security_descriptor_length),
    api!(Advapi32, "GetSecurityDescriptorOwner", pure(described) get_security_descriptor_owner),
    api!(Advapi32, "InitializeSecurityDescriptor", pure(described) initialize_security_descriptor),
    api!(Advapi32, "IsValidSecurityDescriptor", pure(described) is_valid_security_descriptor),
    api!(Advapi32, "SetSecurityDescriptorDacl", pure(described) set_security_descriptor_dacl),
    api!(Advapi32, "SetSecurityDescriptorGroup", pure(described) set_security_descriptor_group),
    api!(Advapi32, "SetSecurityDescriptorOwner", pure(described) set_security_descriptor_owner),
    api!(Advapi32, "SetSecurityDescriptorSacl", pure(described) set_security_descriptor_sacl),
];

/// 記述子の関数が借りるもの。
fn described<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Described<'a> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    Described { guest: guest(ctx), word }
}
