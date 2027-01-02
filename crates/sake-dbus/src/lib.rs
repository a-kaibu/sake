//! D-Bus の伝文 (D-Bus Specification の「Message Protocol」)。バイト列を受けて値やバイト列を返すだけで、ソケットもゲストも知らない。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`signature`] | 型の署名 |
//! | [`value`] | 値 |
//! | [`names`] | オブジェクトの道・バスの名・インタフェースの名・部材の名 |
//! | [`message`] | 伝文の見出しと本体 |
//! | [`bus`] | 認証・名前・マッチの規則・配送 |
//!
//! 正しさは本物の dbus-daemon で決める: こちらで書いた伝文を届けさせ、受けたものを読む。1 バイト壊した伝文を
//! dbus-daemon が断るかどうかも、こちらの読み手と比べる (tests/daemon.rs)。

pub mod bus;
pub mod message;
pub mod names;
pub mod signature;
pub mod value;
mod wire;

pub use self::wire::Invalid;
pub use sake_num::Endian;
