//! PDB を探すパス。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};

/// パスのディレクトリ (末尾の `\` を含む)。区切りが無ければ空。
#[must_use]
pub fn directory(path: &[u8]) -> &[u8] {
    let end = path.iter().rposition(|&byte| byte == b'\\' || byte == b'/').map(|at| at.wrapping_add(1)).absent(Absent::NotFound, 0);
    path.get(..end).absent(Absent::PastEnd, &[])
}

/// 記録のパス `pdb` のファイルを探す所: 記録のまま、現在のディレクトリ、像のディレクトリ `beside`、`;` で区切った道 `search`。
#[must_use]
pub fn candidates(pdb: &[u8], beside: &[u8], search: &[u8]) -> Vec<Vec<u8>> {
    let name = pdb.get(directory(pdb).len()..).absent(Absent::PastEnd, &[]);
    let mut found = vec![pdb.to_vec(), name.to_vec(), [beside, name].concat()];
    for entry in search.split(|&byte| byte == b';') {
        if !entry.is_empty() {
            found.push([entry, b"\\", name].concat());
        }
    }
    found
}
