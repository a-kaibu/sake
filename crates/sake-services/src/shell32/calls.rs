//! 処理が sake-shell32-core の [`Shell`] だけに触る関数の行。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::stopped;
use sake::win::word::Word;
use sake_shell32_core::com::Interface;
use sake_shell32_core::shell::{Known, Shell};
use sake_shell32_core::{argv, folders, item, itemlist, mkdir, prepare};
use sake_winapi::alloc::Blocks;
use sake_winapi::step::Halt;
use sake_winfiles::searching::Searching;

use super::{Shell32, needs};

/// この表の関数。
pub(super) static APIS: [Api; 19] = [
    api!(Shell32, "CommandLineToArgvW", address_answer pure(mut lent) argv::calls::command_line_to_argv_w, loads CommandLine),
    api!(Shell32, "ILCreateFromPathW", narrow pure(mut lent) item::parsing::il_create_from_path_w, loads Unmeasured),
    api!(Shell32, "ILFree", pure(mut lent) itemlist::calls::il_free),
    api!(Shell32, "IsUserAnAdmin", pure(mut lent) folders::calls::is_user_an_admin),
    api!(Shell32, "SHCreateDirectory", pure(mut lent) mkdir::calls::sh_create_directory),
    api!(Shell32, "SHCreateDirectoryExA", pure(mut lent) mkdir::calls::sh_create_directory_ex_a),
    api!(Shell32, "SHCreateDirectoryExW", pure(mut lent) mkdir::calls::sh_create_directory_ex_w),
    api!(Shell32, "SHCreateItemFromParsingName", narrow pure(mut lent) item::calls::sh_create_item_from_parsing_name, loads Unmeasured),
    api!(Shell32, "SHGetFolderLocation", pure(mut lent) itemlist::calls::sh_get_folder_location, loads FolderList),
    api!(Shell32, "SHGetFolderPathA", pure(mut lent) folders::calls::sh_get_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetFolderPathW", pure(mut lent) folders::calls::sh_get_folder_path_w, loads FolderPath),
    api!(Shell32, "SHGetKnownFolderPath", pure(mut lent) folders::calls::sh_get_known_folder_path, loads FolderPath),
    api!(Shell32, "SHGetPathFromIDListA", pure(mut lent) itemlist::calls::sh_get_path_from_id_list_a),
    api!(Shell32, "SHGetPathFromIDListW", pure(mut lent) itemlist::calls::sh_get_path_from_id_list_w),
    api!(Shell32, "SHGetSpecialFolderLocation", pure(mut lent) itemlist::calls::sh_get_special_folder_location, loads FolderList),
    api!(Shell32, "SHGetSpecialFolderPathA", pure(mut lent) folders::calls::sh_get_special_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetSpecialFolderPathW", pure(mut lent) folders::calls::sh_get_special_folder_path_w, loads FolderPath),
    api!(Shell32, "SHParseDisplayName", narrow pure(mut lent) item::parsing::sh_parse_display_name, loads Unmeasured),
    api!(Shell32, "SHPathPrepareForWriteA", pure(mut lent) prepare::sh_path_prepare_for_write_a),
];

/// 処理の関数へ貸す文脈。
pub(super) struct Lent<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Shell32>);

/// 処理の関数へ文脈を貸す。
pub(super) const fn lent<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Shell32>) -> Lent<'a, 'w, 'e> {
    Lent(ctx)
}

impl Shell for Lent<'_, '_, '_> {
    fn files(&mut self) -> &mut dyn Searching {
        self.0
    }

    fn heap(&mut self) -> &mut dyn Blocks {
        self.0
    }

    fn known(&mut self) -> &mut Known {
        &mut self.0.dll_mut().known
    }

    fn word(&self) -> Word {
        needs::word(self.0)
    }

    fn exe_path(&self) -> Vec<u16> {
        self.0.view().exe_path_wide()
    }

    fn com_ready(&mut self) -> bool {
        needs::com_initialized(self.0)
    }

    fn create(&mut self, interface: Interface) -> Result<u32, Halt> {
        let interface = match interface {
            Interface::Item => &super::item::ISHELLITEM,
            Interface::ItemUnknown => &super::item::IUNKNOWN,
        };
        self.0.com_object(interface).map_err(stopped)
    }

    fn discard(&mut self, pointer: u32) -> Result<(), Halt> {
        self.0.free_com_object(pointer).map_err(stopped)
    }
}
