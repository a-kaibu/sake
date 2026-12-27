//! `dirname`。

/// 終わりの `/` を落とす。
fn without_slashes(mut part: &[u8]) -> &[u8] {
    while let Some(rest) = part.strip_suffix(b"/") {
        part = rest;
    }
    part
}

/// 終わりの、`/` でない文字の並びを落とす。
const fn without_name(mut part: &[u8]) -> &[u8] {
    while let Some((last, rest)) = part.split_last() {
        if *last == b'/' {
            break;
        }
        part = rest;
    }
    part
}

/// `path` の親の名前 (POSIX の `dirname`)。空は "."。
///
/// # 契約
/// - 後: 親に名前を足した道の親は、元の親 @test(the_parent_of_a_child_is_its_directory)
#[must_use]
pub fn parent(path: &[u8]) -> Vec<u8> {
    // (終わりの `/`、最後の名前、その前の `/` の順に落とす)
    let directory = without_slashes(without_name(without_slashes(path)));
    match (directory, path.first()) {
        ([], Some(b'/')) => b"/".to_vec(),
        ([], _) => b".".to_vec(),
        (directory, _) => directory.to_vec(),
    }
}

#[cfg(test)]
mod tests;
