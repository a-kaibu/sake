//! ファイルの記述子を引き、置く関数。処理は [`sake_winfiles::securing`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake_winfiles::securing::{
    get_file_security_a, get_file_security_w, set_file_security_a, set_file_security_w, get_named_security_info_a, get_named_security_info_w, get_security_info, set_named_security_info_a, set_named_security_info_w, set_security_info,
};

use crate::Advapi32;

/// 関数が借りる、kernel32 の文脈。
type Files<'a, 'e> = Ctx<'a, 'e, Kernel32>;

/// 記述子の関数。
pub static APIS: [Api; 10] = [
    api!(Advapi32, "GetFileSecurityA", pure(files) get_file_security_a::<Files<'_, '_>>),
    api!(Advapi32, "GetFileSecurityW", pure(files) get_file_security_w::<Files<'_, '_>>),
    api!(Advapi32, "SetFileSecurityA", pure(files) set_file_security_a::<Files<'_, '_>>),
    api!(Advapi32, "SetFileSecurityW", pure(files) set_file_security_w::<Files<'_, '_>>),
    api!(Advapi32, "GetNamedSecurityInfoA", pure(files) get_named_security_info_a::<Files<'_, '_>>),
    api!(Advapi32, "GetNamedSecurityInfoW", pure(files) get_named_security_info_w::<Files<'_, '_>>),
    api!(Advapi32, "GetSecurityInfo", pure(files) get_security_info::<Files<'_, '_>>),
    api!(Advapi32, "SetNamedSecurityInfoA", pure(files) set_named_security_info_a::<Files<'_, '_>>),
    api!(Advapi32, "SetNamedSecurityInfoW", pure(files) set_named_security_info_w::<Files<'_, '_>>),
    api!(Advapi32, "SetSecurityInfo", pure(files) set_security_info::<Files<'_, '_>>),
];

/// 同じ呼び出しの、kernel32 の文脈。
fn files<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Advapi32>) -> Files<'a, 'e> {
    ctx.base()
}
