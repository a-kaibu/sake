//! IWICStream。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。
//! - Revert・LockRegion・UnlockRegion・Clone・CopyTo・SetSize は、初期化の前でも引数が NULL でも E_NOTIMPL。
//! - Commit は旗によらず、初期化の後なら S_OK。

pub mod calls;
