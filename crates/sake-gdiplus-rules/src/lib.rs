//! GDI+ の位置と寸法の計算。値を受けて値を返すだけで、ゲストの状態もメモリも知らないので、`sake` を作らずに試験できる。
//!
//! 長さは単精度の [`Real`](sake_vector::real::Real) のままで、丸めと式の順序は Windows の実機で測ったもの (docs/measured/gdiplus.md)。

#[cfg(flux)]
extern crate flux_core;

pub mod decoration;
