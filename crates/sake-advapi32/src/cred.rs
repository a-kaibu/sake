//! 資格情報の関数。処理は [`sake_advapi32_core::cred`]。

use sake::win::word::Word;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::run::CodePage;
use sake::win::step::Blocks;
use sake_advapi32_core::cred::Vault;
use sake_advapi32_core::cred::listing::{cred_enumerate_a, cred_enumerate_w, cred_read_domain_credentials_a, cred_read_domain_credentials_w};
use sake_advapi32_core::cred::marshaling::{
    cred_free, cred_get_session_types, cred_is_marshaled_credential_a, cred_is_marshaled_credential_w, cred_marshal_credential_a, cred_marshal_credential_w,
    cred_unmarshal_credential_a, cred_unmarshal_credential_w,
};
use sake_advapi32_core::cred::storing::{cred_delete_a, cred_delete_w, cred_read_a, cred_read_w, cred_write_a, cred_write_w};
use sake_advapi32_core::store::Store;

use crate::Advapi32;
use crate::sid::{blocks, guest};

/// 資格情報の関数。
pub static APIS: [Api; 18] = [
    api!(Advapi32, "CredDeleteA", pure(Safe) cred_delete_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredDeleteW", pure(Safe) cred_delete_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredEnumerateA", pure(Safe) cred_enumerate_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredEnumerateW", pure(Safe) cred_enumerate_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredFree", pure(blocks) cred_free),
    api!(Advapi32, "CredGetSessionTypes", pure(guest) cred_get_session_types),
    api!(Advapi32, "CredIsMarshaledCredentialA", pure(Safe) cred_is_marshaled_credential_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredIsMarshaledCredentialW", pure(Safe) cred_is_marshaled_credential_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredMarshalCredentialA", pure(Safe) cred_marshal_credential_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredMarshalCredentialW", pure(Safe) cred_marshal_credential_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredReadA", pure(Safe) cred_read_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredReadDomainCredentialsA", pure(Safe) cred_read_domain_credentials_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredReadDomainCredentialsW", pure(Safe) cred_read_domain_credentials_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredReadW", pure(Safe) cred_read_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredUnmarshalCredentialA", pure(Safe) cred_unmarshal_credential_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredUnmarshalCredentialW", pure(Safe) cred_unmarshal_credential_w::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredWriteA", pure(Safe) cred_write_a::<Safe<'_, '_, '_>>),
    api!(Advapi32, "CredWriteW", pure(Safe) cred_write_w::<Safe<'_, '_, '_>>),
];

/// 関数の文脈から資格情報の置き場を借りる口。
struct Safe<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Advapi32>);

impl Vault for Safe<'_, '_, '_> {
    fn blocks(&mut self) -> &mut dyn Blocks {
        self.0
    }

    fn store(&mut self) -> &mut Store {
        &mut self.0.dll_mut().credentials
    }

    fn code_page(&self) -> CodePage {
        self.0.core().code_page
    }

    fn word(&self) -> Word {
        self.0.view().word()
    }

    fn now(&mut self) -> u64 {
        self.0.env().host.wall().utc
    }
}
