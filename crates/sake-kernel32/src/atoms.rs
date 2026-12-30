//! アトムの表の行。処理は [`sake_kernel32_core::atoms::calls`]。

use kome::ProcessId;
use sake::end::{End, Unsupported};
use sake::guest::Va;
use sake::win::Env;
use sake::win::api::{Api, api};
use sake::win::kernel32::atoms::desk;
use sake::win::step::{Guest, Halt};
use sake_cpu::exec::MemFault;
use sake_kernel32_core::atoms::Named;
use sake_kernel32_core::atoms::calls::names::{get_atom_name_a, get_atom_name_w, global_get_atom_name_a, global_get_atom_name_w};
use sake_kernel32_core::atoms::calls::{
    add_atom_a, add_atom_w, delete_atom, find_atom_a, find_atom_w, global_add_atom_a, global_add_atom_w, global_delete_atom, global_find_atom_a, global_find_atom_w,
    init_atom_table, read_name,
};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::encoding::Encoding;

/// アトムの関数。
pub static APIS: [Api; 15] = [
    api!(Kernel32, "AddAtomA", narrow pure(desk) add_atom_a),
    api!(Kernel32, "AddAtomW", narrow pure(desk) add_atom_w),
    api!(Kernel32, "DeleteAtom", narrow pure(desk) delete_atom),
    api!(Kernel32, "FindAtomA", narrow pure(desk) find_atom_a),
    api!(Kernel32, "FindAtomW", narrow pure(desk) find_atom_w),
    api!(Kernel32, "GetAtomNameA", narrow pure(desk) get_atom_name_a),
    api!(Kernel32, "GetAtomNameW", narrow pure(desk) get_atom_name_w),
    api!(Kernel32, "GlobalAddAtomA", narrow pure(desk) global_add_atom_a),
    api!(Kernel32, "GlobalAddAtomW", narrow pure(desk) global_add_atom_w),
    api!(Kernel32, "GlobalDeleteAtom", narrow pure(desk) global_delete_atom),
    api!(Kernel32, "GlobalFindAtomA", narrow pure(desk) global_find_atom_a),
    api!(Kernel32, "GlobalFindAtomW", narrow pure(desk) global_find_atom_w),
    api!(Kernel32, "GlobalGetAtomNameA", narrow pure(desk) global_get_atom_name_a),
    api!(Kernel32, "GlobalGetAtomNameW", narrow pure(desk) global_get_atom_name_w),
    api!(Kernel32, "InitAtomTable", narrow pure(desk) init_atom_table),
];

/// ほかの DLL が受けたアトムの名前の引数 `addr` を読む。触れなければ、その `MemFault`。
///
/// # 契約
/// - 拒む: コードページ `code_page` に無い字の名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: [`read_name`] の値 @test(sake::guests propwide::the_default_host_matches_windows)
pub fn read_atom_name(process: ProcessId, env: &mut Env<'_>, api: &'static str, addr: u32, (form, code_page): (Encoding, CodePage)) -> Result<Result<Named, MemFault>, End> {
    match read_name(Guest::new(env, process), Va::new(addr), (form, code_page)) {
        Ok(named) => Ok(Ok(named)),
        Err(Halt::Fault(fault)) => Ok(Err(fault)),
        Err(Halt::Refused(case)) => Err(End::Unsupported(Unsupported::Api { api, case })),
        Err(Halt::Exhausted(resource)) => Err(End::Limit(resource)),
        Err(Halt::Storage(error)) => Err(End::Host(error)),
        Err(Halt::Broken(broken)) => Err(End::Broken(broken)),
    }
}
