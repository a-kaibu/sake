//! userenv の関数。処理は [`sake_advapi32_core::profile`]。

use sake::win::api::{Api, api};
use sake_advapi32_core::profile::get_user_profile_directory_w;
use sake_save::Save;

use crate::token::tokens;

/// userenv の状態 (プロセスごと)。持つものは無い。
#[derive(Debug, Default, Save)]
pub struct Userenv;

sake::win::leaf::leaf!(Userenv, Userenv);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 1] = [api!(Userenv, "GetUserProfileDirectoryW", pure(tokens::<Userenv>) get_user_profile_directory_w)];

impl sake::win::ctx::SetsLastError for Userenv {}
