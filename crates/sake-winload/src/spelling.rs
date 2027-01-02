//! 読み込む DLL のファイルの名前と道筋の綴り。

use sake_host::HostPath;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;

#[cfg(test)]
mod tests;

/// 名前の最後の部分に `.` が無ければ `.DLL` を足し、`.` で終わればそれを外した名前。最後の部分は最後の `\` か `/` の後。
#[must_use]
pub fn with_extension(text: &str) -> String {
    if let Some(bare) = text.strip_suffix('.') {
        return bare.to_owned();
    }
    let last = text.rsplit(['\\', '/']).next().absent(Absent::Empty, text);
    if last.contains('.') { text.to_owned() } else { format!("{text}.DLL") }
}

/// 道筋 `path` の、ゲストから見える名前 (`C:\` から、部分を `\` でつなぐ)。ASCII でない部分があれば `None`
/// (GetModuleFileNameA の変換と合わせて測っていない)。
#[must_use]
pub fn shown(path: &HostPath) -> Option<String> {
    let parts: Option<Vec<&str>> = path.parts().iter().map(|part| part.as_str().filter(|text| text.is_ascii())).collect();
    parts.map(|parts| format!("C:\\{}", parts.join("\\")))
}

/// ディレクトリ `dir` のファイル `file` の道筋。
#[must_use]
pub fn inside(dir: &HostPath, file: &str) -> HostPath {
    dir.child(Wtf8::from(file))
}

/// 道筋 `path` のディレクトリと、[`with_extension`] のファイルの名前。根か、ファイルの名前が ASCII でなければ `None`。
#[must_use]
pub fn split_file(path: &HostPath) -> Option<(HostPath, String)> {
    let (last, parents) = path.parts().split_last()?;
    let file = last.as_str().filter(|text| text.is_ascii())?;
    Some((HostPath::new(parents.to_vec()), with_extension(file)))
}
