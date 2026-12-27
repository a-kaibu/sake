//! ShellExecuteEx の形の読み分け (`measured_shape`) の性質。Windows 実機との照合は guest/shellrun.c と guest/runas.c の縦断試験。

use super::measured_shape;

/// 測った形は cbSize 60・fMask 0x800540 で、lpIDList から hIcon と hInstApp が 0 のときだけ。窓・文字列・nShow・hProcess は見ない。
#[kani::proof]
#[kani::unwind(2)]
fn shell_execute_shape() {
    let fields: [u32; 15] = kani::any();
    let expected = fields[0] == 60 && fields[1] == 0x0080_0540 && fields[8] == 0 && fields[9] == 0 && fields[10] == 0 && fields[11] == 0 && fields[12] == 0 && fields[13] == 0;
    assert_eq!(measured_shape(&fields), expected);
    let mut other = fields;
    for index in [2, 3, 4, 5, 6, 7, 14] {
        other[index] = kani::any();
    }
    assert_eq!(measured_shape(&other), expected);
}
