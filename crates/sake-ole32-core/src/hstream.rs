//! HGLOBAL の上の流れ (`CreateStreamOnHGlobal` とその IStream) の状態と、方法の計算。
//!
//! Windows 実機 (guest/olepicture.golden・guest/olestream.golden・guest/olepicpos.golden) で測った。
//! - CreateStreamOnHGlobal: S_OK で最後のエラーを 0 にする。流れの参照は 1。NULL の HGLOBAL なら空の動かせるブロックを作る。
//!   HGLOBAL の鍵の数は変えない。
//! - IUnknown・ISequentialStream・IStream の面は同じポインタ。
//! - 最後の流れが消えると、fDeleteOnRelease なら HGLOBAL を解放し、最後のエラーを (解放しなくても) 0 にする。
//! - Commit と Revert は何もしないで S_OK、LockRegion と UnlockRegion は STG_E_INVALIDFUNCTION。
//! - Stat は種類 (STGTY_STREAM) と大きさの他は全て 0 で、旗は見ない (名前は NULL)。
//! - 流れは作ったときの GlobalSize の大きさを覚える。後でゲストが HGLOBAL を大きくしても流れの大きさは変わらない。
//! - 中身に触れるときは GlobalLock と GlobalUnlock で挟む。鍵の無い動かせるブロックなら最後のエラーが 0 になる。触れない読み書き
//!   (0 バイト、終わりから先の読み) は最後のエラーを変えない。
//! - 終わりを越える書き込みは、書く分も入れたちょうどの大きさに GlobalReAlloc し、間は 0 になる。0 バイトの書き込みも、位置が
//!   終わりより先なら位置まで伸ばす。

pub mod calls;
pub mod copy;
pub mod life;
pub mod table;
pub mod transfer;
pub mod want;
#[cfg(test)]
mod tests;

/// STG_E_INVALIDFUNCTION
pub const STG_E_INVALIDFUNCTION: u32 = 0x8003_0001;
/// STG_E_SEEKERROR
pub const STG_E_SEEKERROR: u32 = 0x8003_0019;
/// E_INVALIDARG
pub const E_INVALIDARG: u32 = 0x8007_0057;
