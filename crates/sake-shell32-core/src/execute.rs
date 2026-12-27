//! ShellExecuteExA の名前と子のコマンド行 (guest/runas.golden)。

/// 受ける名前の拡張子。
const EXE: &[u8] = b".exe";

/// 子に渡す名前と引数。
pub struct Command<'a> {
    /// 実行ファイルの名前。
    pub file: &'a [u8],
    /// 引数。
    pub parameters: &'a [u8],
}

/// 測った名前の形か: ドライブと `\` で始まり (`X:\`)、`.exe` (大文字小文字を区別しない) で終わる。
///
/// # 契約
/// - 後: 長さが 7 以上で、0 番目が英字、1 番目が `:`、2 番目が `\`、最後の 4 バイトが大文字小文字を区別せず `.exe` なら真 @kani(shell_execute_file)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[must_use]
pub fn measured_file(file: &[u8]) -> bool {
    let [drive, b':', b'\\', ..] = file else {
        return false;
    };
    let Some(tail) = file.len().checked_sub(EXE.len()).and_then(|start| file.get(start..)) else {
        return false;
    };
    file.len() > EXE.len().saturating_add(2) && drive.is_ascii_alphabetic() && tail.eq_ignore_ascii_case(EXE)
}

/// 子のコマンド行: 引用符つきの名前、空白一つ、引数 (guest/runas.golden の child.quoted・child.tail)。
///
/// # 契約
/// - 後: `"` + `file` + `"` + ` ` + `parameters` @kani(shell_execute_command)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[must_use]
pub fn command_line(&Command { file, parameters }: &Command<'_>) -> Vec<u8> {
    let mut line = Vec::with_capacity(file.len().saturating_add(parameters.len()).saturating_add(3));
    line.push(b'"');
    line.extend_from_slice(file);
    line.extend_from_slice(b"\" ");
    line.extend_from_slice(parameters);
    line
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
