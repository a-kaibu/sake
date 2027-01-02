//! 処理が sake-shell32-core の [`Shell`] だけに触る関数の行。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::stopped;
use sake::pe::Resources;
use sake::win::word::Word;
use sake_kernel32::global;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::memory::heaps::global::Contents;
use sake_shell32_core::com::Interface;
use sake_shell32_core::execute::calls::{ShellExecute, ShellExecuteEx};
use sake_shell32_core::extract::calls::{ExtractIconA, Extracted};
use sake_shell32_core::fileinfo::calls::ShGetFileInfoA;
use sake_shell32_core::shell::{Known, Shell, Window};
use sake_shell32_core::notify::calls::{shell_notify_icon, shell_notify_icon_get_rect};
use sake_shell32_core::appid::{get_app_user_model_id, set_app_user_model_id};
use sake_shell32_core::{argv, dropfiles, fileop, folders, item, itemlist, mkdir, prepare, store};
use sake_user32::picture::{Picture, extracted, mono32};
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Ansi, Handle, Hwnd, Wide};
use sake_winapi::step::Halt;
use sake_winfiles::arranging::Arranging;

use super::{Shell32, needs};

/// この表の関数。
pub(super) static APIS: [Api; 38] = [
    api!(Shell32, "CommandLineToArgvW", address_answer pure(mut lent) argv::calls::command_line_to_argv_w, loads CommandLine),
    api!(Shell32, "DragFinish", pure(mut lent) dropfiles::calls::drag_finish, loads ShellMalloc),
    api!(Shell32, "DragQueryFileA", pure(mut lent) dropfiles::calls::drag_query_file_a, loads ShellMalloc),
    api!(Shell32, "DragQueryFileW", pure(mut lent) dropfiles::calls::drag_query_file_w, loads ShellMalloc),
    api!(Shell32, "DragQueryPoint", pure(mut lent) dropfiles::calls::drag_query_point, loads ShellMalloc),
    api!(Shell32, "ExtractIconA", step(mut lent) ExtractIconA),
    api!(Shell32, "GetCurrentProcessExplicitAppUserModelID", pure(mut lent) get_app_user_model_id),
    api!(Shell32, "ILCreateFromPathW", address_answer pure(mut lent) item::parsing::il_create_from_path_w, loads Unmeasured),
    api!(Shell32, "ILFree", pure(mut lent) itemlist::calls::il_free),
    api!(Shell32, "IsUserAnAdmin", pure(mut lent) folders::calls::is_user_an_admin),
    api!(Shell32, "SHCreateDirectory", pure(mut lent) mkdir::calls::sh_create_directory),
    api!(Shell32, "SHCreateDirectoryExA", pure(mut lent) mkdir::calls::sh_create_directory_ex_a),
    api!(Shell32, "SHCreateDirectoryExW", pure(mut lent) mkdir::calls::sh_create_directory_ex_w),
    api!(Shell32, "SHCreateItemFromParsingName", pure(mut lent) item::calls::sh_create_item_from_parsing_name, loads Unmeasured),
    api!(Shell32, "SHFileOperationA", pure(mut lent) fileop::calls::sh_file_operation_a),
    api!(Shell32, "SHFileOperationW", pure(mut lent) fileop::calls::sh_file_operation_w),
    api!(Shell32, "SHFreeNameMappings", pure(mut lent) fileop::calls::sh_free_name_mappings),
    api!(Shell32, "SHGetFileInfoA", step(mut lent) ShGetFileInfoA),
    api!(Shell32, "SHGetFolderLocation", pure(mut lent) itemlist::calls::sh_get_folder_location, loads FolderList),
    api!(Shell32, "SHGetFolderPathA", pure(mut lent) folders::calls::sh_get_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetFolderPathW", pure(mut lent) folders::calls::sh_get_folder_path_w, loads FolderPath),
    api!(Shell32, "SHGetKnownFolderPath", pure(mut lent) folders::calls::sh_get_known_folder_path, loads FolderPath),
    api!(Shell32, "SHGetPathFromIDListA", pure(mut lent) itemlist::calls::sh_get_path_from_id_list_a),
    api!(Shell32, "SHGetPathFromIDListW", pure(mut lent) itemlist::calls::sh_get_path_from_id_list_w),
    api!(Shell32, "SHGetPropertyStoreForWindow", pure(mut lent) store::calls::sh_get_property_store_for_window, loads Unmeasured),
    api!(Shell32, "SHGetSpecialFolderLocation", pure(mut lent) itemlist::calls::sh_get_special_folder_location, loads FolderList),
    api!(Shell32, "SHGetSpecialFolderPathA", pure(mut lent) folders::calls::sh_get_special_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetSpecialFolderPathW", pure(mut lent) folders::calls::sh_get_special_folder_path_w, loads FolderPath),
    api!(Shell32, "SHParseDisplayName", pure(mut lent) item::parsing::sh_parse_display_name, loads Unmeasured),
    api!(Shell32, "SHPathPrepareForWriteA", pure(mut lent) prepare::sh_path_prepare_for_write_a),
    api!(Shell32, "Shell_NotifyIconA", pure(mut lent) shell_notify_icon::<Ansi>, loads Unmeasured),
    api!(Shell32, "Shell_NotifyIconGetRect", pure(mut lent) shell_notify_icon_get_rect, loads Unmeasured),
    api!(Shell32, "Shell_NotifyIconW", pure(mut lent) shell_notify_icon::<Wide>, loads Unmeasured),
    api!(Shell32, "SetCurrentProcessExplicitAppUserModelID", pure(mut lent) set_app_user_model_id),
    api!(Shell32, "ShellExecuteA", step(mut lent) ShellExecute<Ansi>, loads Unmeasured),
    api!(Shell32, "ShellExecuteExA", step(mut lent) ShellExecuteEx<Ansi>, loads Unmeasured),
    api!(Shell32, "ShellExecuteExW", step(mut lent) ShellExecuteEx<Wide>, loads Unmeasured),
    api!(Shell32, "ShellExecuteW", step(mut lent) ShellExecute<Wide>, loads Unmeasured),
];

/// 処理の関数へ貸す文脈。
pub(super) struct Lent<'a, 'w, 'e>(&'a mut Ctx<'w, 'e, Shell32>);

/// 処理の関数へ文脈を貸す。
pub(super) const fn lent<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Shell32>) -> Lent<'a, 'w, 'e> {
    Lent(ctx)
}

impl Shell for Lent<'_, '_, '_> {
    fn files(&mut self) -> &mut dyn Arranging {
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

    fn window(&mut self, hwnd: Hwnd) -> Window {
        needs::window(self.0, hwnd)
    }

    fn code_page(&self) -> CodePage {
        self.0.core().code_page
    }

    fn block(&mut self, handle: Handle) -> Result<Contents, Halt> {
        global::contents(&mut self.0.base(), "GlobalLock", handle.0).map_err(stopped)
    }

    fn free_block(&mut self, handle: Handle) -> Result<(), Halt> {
        global::free_block(&mut self.0.base(), "GlobalFree", handle.0).map_err(stopped)
    }

    fn create(&mut self, interface: Interface) -> Result<u32, Halt> {
        let interface = match interface {
            Interface::Item => &super::item::ISHELLITEM,
            Interface::ItemUnknown => &super::item::IUNKNOWN,
            Interface::Store => &super::store::IPROPERTYSTORE,
            Interface::StoreUnknown => &super::store::IUNKNOWN,
        };
        self.0.com_object(interface).map_err(stopped)
    }

    fn discard(&mut self, pointer: u32) -> Result<(), Halt> {
        self.0.free_com_object(pointer).map_err(stopped)
    }

    fn own_resources(&self) -> Option<(u32, Resources)> {
        let core = self.0.core();
        match core.resources_of(core.image_base) {
            Ok(Some(resources)) => Some((core.image_base, resources.clone())),
            Ok(None) | Err(_) => None,
        }
    }

    fn extracted(&mut self, icon: Extracted) -> Option<u32> {
        let (_, desk, core, _) = self.0.layers();
        let picture = match icon {
            Extracted::Folder => Picture::Folder,
            Extracted::Own(group, planes) => Picture::Resource(core.image_base, group, planes.map(mono32)),
            Extracted::File(planes) => Picture::Extracted(planes.map(mono32)),
        };
        extracted(&mut desk.user, picture).map(|handle| handle.0)
    }
}
