//! DirectInput の装置の、ゲストに依らない部分: データの形式 (`c_dfDIKeyboard`・`c_dfDIMouse`・軸を一つだけの形) と状態の並べ方。

pub mod caps;
pub mod custom;
pub mod described;
pub mod edition;
pub mod force;
mod format;
pub mod guids;
pub mod keyboard;
pub mod layout;
pub mod level;
pub mod mouse;
pub mod objects;
pub mod property;
pub mod queue;
