//! ゲストのメモリの見張り ([`sake_guestmem::backing::Backing::watch`]): 見張った頁に見えている実体の頁への
//! 書き込みは、どのアドレス (同じ実体の別名の頁) から書いても数え、それ以外の書き込みは数えない。
//! 無作為な見張りと書き込みの列を、実体の頁の模型と比べる (性質試験)。
//!
//! 頁の世代 ([`sake_guestmem::backing::Backing::generation`]): 頁に見えるバイト (どの実体のどの頁か)・頁の
//! 権限・その実体の頁の内容のどれかが変われば必ず変わり、一つの実体の区間に見えている頁では、他の
//! 頁の対応・保護の変更では変わらない。無作為な対応・保護・書き込みの列を模型と比べる。

#[cfg(test)]
#[path = "../common/memory_kernel.rs"]
mod memory_kernel;

#[cfg(test)]
#[path = "../common/memory_layout.rs"]
mod memory_layout;

#[cfg(test)]
mod writes;
#[cfg(test)]
mod generations;
#[cfg(test)]
mod accesses;
#[cfg(test)]
mod tables;
