//! 実ホスト (`host::native::NativeHost`) の開き方を、ファイルの有無と作り方の表の模型と比べる。
//! 名前は ASCII の大文字と小文字を区別せずに探し、無いディレクトリの下は PathNotFound、
//! ディレクトリは IsDirectory、作らない指定で無ければ NotFound、新しく作る指定で既にあれば
//! AlreadyExists。開けばホストに置かれ、切り詰めれば長さは 0。識別は開くたびに違う。
//! ディレクトリを作る・消す、ファイルを作る・消すの任意の並びで、実ホストと偽のホストの答えが同じ。

#[path = "../../../sake/tests/common/storage.rs"]
mod storage;
#[cfg(test)]
mod opening;
#[cfg(test)]
mod changes;
#[cfg(test)]
mod clock;
