//! 装置の文脈 (ID2D1DeviceContext) の作り方と、描画先に無い方法。
//!
//! 描く方法と状態の方法は、ウィンドウや合わせた描画先と同じ関数 ([`super::draw`]、[`super::state`]) が答える。描く先の無い文脈は、大きさも形式も 0 で、
//! 描く方法が誤りを覚える (guest/d2dcontext.golden と d2dunset.golden)。


