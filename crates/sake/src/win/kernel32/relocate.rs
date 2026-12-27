//! ファイルを移す・写す関数 (kernel32 の `MoveFileA`・`MoveFileExA`・`CopyFileA` と W 版)。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::folders::read_path_in`] で記憶域の道筋にし、移す・写すは
//! 記憶域 ([`crate::host::Namespace::relocate`]) に任せる。開いているファイルとの共有の判定と、記憶域の失敗を
//! Windows のエラーへ写す表は関数ごとに違う。規則は全て Windows 実機で測った (guest/movecopy.golden)。W 版は
//! 名前を UTF-16 で読む他は A 版と同じ (同じ列を W 版で動かした guest/movecopyw.golden)。


