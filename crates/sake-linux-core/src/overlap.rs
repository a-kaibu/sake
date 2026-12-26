//! 同じファイルの重なる範囲への `sendfile`。Linux はページを写さずに渡して前から一バイトずつ書くので、先に書いた内容が後で読まれる。

/// 読み始めの `distance` バイト後ろへ書くときの、書かれる内容にする。`data` は写す前に読んだもの。
///
/// # 契約
/// - 後: `distance` が 0 でなければ、始めの `distance` バイトを繰り返したもの。0 なら変えない @test(sake-linux-core overlap::tests::later_bytes_repeat_the_first_ones)
pub fn carried(data: &mut [u8], distance: usize) {
    if distance == 0 {
        return;
    }
    let mut rest = data;
    while let Some((written, following)) = rest.split_at_mut_checked(distance) {
        for (to, from) in following.iter_mut().zip(written.iter()) {
            *to = *from;
        }
        rest = following;
    }
}

#[cfg(test)]
mod tests;
