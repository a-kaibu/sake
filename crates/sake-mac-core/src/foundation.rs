//! 自前の Foundation の、ゲストのメモリを知らない計算。文字列は `NSString` と同じく UTF-16 の並びで持つ。

pub mod case;
pub mod encoding;
pub mod errors;
pub mod geometry;
pub mod indexes;
pub mod library;
pub mod lock;
pub mod log;
pub mod numeral;
pub mod path;
pub mod preferences;
pub mod search;
pub mod string;
pub mod time;
