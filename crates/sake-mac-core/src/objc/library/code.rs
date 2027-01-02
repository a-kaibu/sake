//! libobjc の機械語の組み立て: 関数の始まり、ホストの呼び出し、頁の中と外への呼び出し。

use super::{Call, Returns};

/// 組み立てているコード。
pub(crate) struct Code {
    pub(crate) bytes: Vec<u8>,
    pub(crate) base: u64,
}

impl Code {
    /// 次の関数を 16 バイトの境に始め、番地を返す。
    pub(crate) fn begin(&mut self) -> u64 {
        self.bytes.resize(self.bytes.len().next_multiple_of(16), 0xCC);
        self.base.wrapping_add(sake_num::len64(self.bytes.len()))
    }

    pub(crate) fn put(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// mov eax, 番号 ; syscall
    pub(crate) fn host(&mut self, call: Call) {
        self.put(&[0xB8]);
        self.put(&call.number().to_le_bytes());
        self.put(&[0x0F, 0x05]);
    }

    /// `opcode` の後に、次の命令から番地 `to` までの距離を書く。
    pub(crate) fn relative(&mut self, opcode: u8, to: u64) {
        self.put(&[opcode]);
        let after = self.base.wrapping_add(sake_num::len64(self.bytes.len())).wrapping_add(4);
        let [a, b, c, d, ..] = to.wrapping_sub(after).to_le_bytes();
        self.put(&[a, b, c, d]);
    }

    /// ほかの頁の `to` を呼ぶ (距離が 32 ビットに収まらないので、番地を R11 に置く): mov r11, to ; call r11
    pub(crate) fn call(&mut self, to: u64) {
        self.put(&[0x49, 0xBB]);
        self.put(&to.to_le_bytes());
        self.put(&[0x41, 0xFF, 0xD3]);
    }

    /// 引数を残して送り先を聞き、飛ぶ。`nil` があれば、受け手が 0 のとき何も呼ばずに戻る: レジスタに返す形は 0 を返し、
    /// メモリに返す形は書かずに、その番地を RAX に返す。
    pub(super) fn send(&mut self, call: Call, nil: Option<Returns>) -> u64 {
        let at = self.begin();
        // push rax ; push rcx ; 呼び出し ; pop rcx ; pop rax ; jmp r11
        let mut body = Self { bytes: Vec::new(), base: 0 };
        body.put(&[0x50, 0x51]);
        body.host(call);
        body.put(&[0x59, 0x58, 0x41, 0xFF, 0xE3]);
        if let Some(returns) = nil {
            // test 受け手, 受け手 ; jz 後ろ (送る部分は 14 バイト)
            let receiver = match returns {
                Returns::Registers => 0xFF,
                Returns::Memory => 0xF6,
            };
            self.put(&[0x48, 0x85, receiver, 0x74, 0x0E]);
        }
        self.put(&body.bytes);
        match nil {
            // xor eax, eax ; xor edx, edx ; xorps xmm0, xmm0 ; xorps xmm1, xmm1 ; ret
            Some(Returns::Registers) => self.put(&[0x31, 0xC0, 0x31, 0xD2, 0x0F, 0x57, 0xC0, 0x0F, 0x57, 0xC9, 0xC3]),
            // mov rax, rdi ; ret
            Some(Returns::Memory) => self.put(&[0x48, 0x89, 0xF8, 0xC3]),
            None => {}
        }
        at
    }

    /// 呼び出して戻るだけの関数。
    pub(crate) fn ask(&mut self, call: Call) -> u64 {
        let at = self.begin();
        self.host(call);
        self.put(&[0xC3]);
        at
    }

    /// `first` を呼び、その戻り値を受け手にして `then` へ飛ぶ。
    pub(super) fn chain(&mut self, first: u64, then: u64) -> u64 {
        let at = self.begin();
        // sub rsp, 8 ; call first ; add rsp, 8 ; mov rdi, rax ; jmp then
        self.put(&[0x48, 0x83, 0xEC, 0x08]);
        self.relative(0xE8, first);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x48, 0x89, 0xC7]);
        self.relative(0xE9, then);
        at
    }

    /// 受け手 RDI を RBX に持ち、`next` が 0 でない答えを返す間、`body` をくり返してから `tail` を行って戻る関数。
    pub(crate) fn each(&mut self, next: Call, body: impl FnOnce(&mut Self), tail: impl FnOnce(&mut Self)) -> u64 {
        let at = self.begin();
        // push rbx ; mov rbx, rdi
        self.put(&[0x53, 0x48, 0x89, 0xFB]);
        let again = self.base.wrapping_add(sake_num::len64(self.bytes.len()));
        // mov rdi, rbx ; 次を聞く ; test rax, rax ; jz 抜ける
        self.put(&[0x48, 0x89, 0xDF]);
        self.host(next);
        self.put(&[0x48, 0x85, 0xC0, 0x74, 0]);
        let after = self.bytes.len();
        body(self);
        self.relative(0xE9, again);
        // (抜ける距離は、くり返しの本体を置くと決まる。本体は数バイト)
        let distance = self.bytes.len().saturating_sub(after).to_le_bytes();
        if let (Some(to), [low, ..]) = (self.bytes.get_mut(after.saturating_sub(1)), distance) {
            *to = low;
        }
        tail(self);
        // pop rbx ; ret
        self.put(&[0x5B, 0xC3]);
        at
    }

    /// 番地 `value` を RAX に返す関数。
    pub(super) fn keep(&mut self) -> u64 {
        let at = self.begin();
        // mov rax, rdi ; ret
        self.put(&[0x48, 0x89, 0xF8, 0xC3]);
        at
    }
}
