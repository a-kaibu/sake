//! 子の XSAVE の状態 (NT_X86_XSTATE) の YMM の上の半分。FXSAVE の形 (PTRACE_GETFPREGS) には入らない。

use super::Traced;

/// XSAVE の状態の regset の種類。
const NT_X86_XSTATE: libc::c_int = 0x202;
/// 像の大きさの上限 (AMX の状態を含む標準の形が入る)。書くときは、読んで返った大きさをそのまま使う。
const ROOM: usize = 16384;
/// 頭の XSTATE_BV の位置。
const PRESENT: usize = 512;
/// 状態の番号 2 (YMM の上の半分) の標準の形の位置。
const YMM: usize = 576;

impl Traced {
    /// 子の XSAVE の像と、その長さ。
    fn xstate(&self) -> ([u8; ROOM], usize) {
        let mut image = [0u8; ROOM];
        let mut iov = libc::iovec { iov_base: image.as_mut_ptr().cast(), iov_len: ROOM };
        self.regset(libc::PTRACE_GETREGSET, &mut iov);
        (image, iov.iov_len)
    }

    /// YMM の上の半分を読む。
    pub(super) fn ymm_high(&self) -> [u128; 16] {
        let (image, _) = self.xstate();
        // 状態が初期値なら、像の中身は意味を持たない。
        if image[PRESENT] & 4 == 0 {
            return [0; 16];
        }
        std::array::from_fn(|reg| u128::from_le_bytes(image[YMM + reg * 16..][..16].try_into().unwrap()))
    }

    /// YMM の上の半分を書く。
    pub(super) fn set_ymm_high(&self, values: &[u128; 16]) {
        let (mut image, len) = self.xstate();
        for (to, value) in image[YMM..].as_chunks_mut::<16>().0.iter_mut().zip(values) {
            *to = value.to_le_bytes();
        }
        image[PRESENT] |= 4;
        let mut iov = libc::iovec { iov_base: image.as_mut_ptr().cast(), iov_len: len };
        self.regset(libc::PTRACE_SETREGSET, &mut iov);
    }

    /// XSAVE の状態の regset の要求。
    fn regset(&self, what: libc::c_uint, iov: &mut libc::iovec) {
        // SAFETY: 止まっている自分の子への要求で、`iov` は呼ぶ間だけ有効な自分の像を指す。
        let answer = unsafe { libc::ptrace(what, self.child, NT_X86_XSTATE as usize as *mut libc::c_void, std::ptr::from_mut(iov)) };
        assert_ne!(answer, -1, "ptrace {what}: {}", std::io::Error::last_os_error());
    }
}
