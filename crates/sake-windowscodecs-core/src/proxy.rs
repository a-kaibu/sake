//! COM のメソッドを呼ぶだけの関数 (`IWIC…_Proxy`)。C から WIC を使うための入口。
//!
//! 全て Windows 実機 (guest/wicproxy.golden) で測った。`this` と、要る引数が 0 でないかを見て、`this` の表のメソッドを同じ引数で呼び、その答えを
//! そのまま返す。最後のエラーは触らない。`this` はゲストが自分で作った物でもよい。

pub mod calls;
