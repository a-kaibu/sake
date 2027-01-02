//! アトムの表の行。処理は [`sake_kernel32_core::atoms::calls`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::atoms::desk;
use sake_kernel32_core::atoms::calls::names::{get_atom_name_a, get_atom_name_w, global_get_atom_name_a, global_get_atom_name_w};
use sake_kernel32_core::atoms::calls::{
    add_atom_a, add_atom_w, delete_atom, find_atom_a, find_atom_w, global_add_atom_a, global_add_atom_w, global_delete_atom, global_find_atom_a, global_find_atom_w,
    init_atom_table,
};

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

