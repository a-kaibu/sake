//! メソッドの呼び口の機械語を組み立てる。

use super::{Call, CenterMethod, Code, EventMethod, Method, Send, Sending};

/// 組み立てる先と、ほかのライブラリの番地。
pub(super) struct Assembly {
    pub(super) code: Code,
    pub(super) send: Send,
}

/// [`Assembly::main`] が呼ぶもの。
pub(super) struct Main {
    pub(super) application: u64,
    pub(super) shared: u64,
    pub(super) first: Method,
    pub(super) then: Sending,
    pub(super) run: u64,
    pub(super) exit: u64,
}

impl Assembly {
    /// 4 番目の引数 (RCX は syscall が壊す) を R10 に移してから、ホストを呼んで戻る関数。
    pub(super) fn ask_with_fourth(&mut self, method: Method) -> u64 {
        let at = self.code.begin();
        // mov r10, rcx
        self.code.put(&[0x49, 0x89, 0xCA]);
        self.code.host(Call::App(method));
        self.code.put(&[0xC3]);
        at
    }

    /// [`Assembly::ask_with_fourth`] と同じく呼び、ホストが送るものを返せば送って戻る関数。
    pub(super) fn send_with_fourth(&mut self, method: Method) -> u64 {
        let at = self.code.begin();
        // push rbx (スタックを 16 の倍数にする) ; mov r10, rcx
        self.code.put(&[0x53, 0x49, 0x89, 0xCA]);
        self.code.host(Call::App(method));
        // test rax, rax ; jz 後ろ ; call r11
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x03, 0x41, 0xFF, 0xD3]);
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }

    /// 描く先が無いところの描画。描く先は画面を描く間だけにあり、外で呼ぶと macOS は何もせず戻る
    /// (記録 `guest/mac/golden/appkit-draw.stdout`)。
    pub(super) fn drawing(&mut self) -> u64 {
        let at = self.code.begin();
        self.code.put(&[0xC3]);
        at
    }

    /// ホストを呼んで戻る関数。
    pub(super) fn ask(&mut self, method: Method) -> u64 {
        self.code.ask(Call::App(method))
    }

    /// 送るものを `call` で一度だけ聞き、あれば送って戻る関数。
    pub(super) fn once(&mut self, call: Sending) -> u64 {
        let at = self.code.begin();
        // push rbx (スタックを 16 の倍数にする)
        self.code.put(&[0x53]);
        self.code.host(Call::App(Method::Sending(call)));
        // test rax, rax ; jz 呼び出し (13 バイト) の後ろ
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x0D]);
        self.code.call(self.send.0);
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }

    /// 閉じてよいかを聞いて送り、答えをホストに渡す関数。
    pub(super) fn closing(&mut self) -> u64 {
        let at = self.code.begin();
        // push rbx ; mov rbx, rdi (送った先でも窓を覚えておく)
        self.code.put(&[0x53, 0x48, 0x89, 0xFB]);
        self.code.host(Call::App(Method::Sending(Sending::PerformClose)));
        // test rax, rax ; jz 後ろ (呼び出し 13 + mov 3 + mov 3 + ホスト 7 = 26 バイト)
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x1A]);
        self.code.call(self.send.0);
        // mov rdx, rax ; mov rdi, rbx
        self.code.put(&[0x48, 0x89, 0xC2, 0x48, 0x89, 0xDF]);
        self.code.host(Call::App(Method::Sending(Sending::ShouldClose)));
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }

    /// 次に送るものを `call` で聞いて送ることをくり返し、`tail` を行う関数。
    pub(super) fn drive(&mut self, call: Sending, tail: impl FnOnce(&mut Code)) -> u64 {
        self.code.each(
            Call::App(Method::Sending(call)),
            |code| {
                // call r11 (送る関数はホストが決める: `objc_msgSend` か、ブロックの本体)
                code.put(&[0x41, 0xFF, 0xD3]);
                // mov rdx, rax (答えを次に聞くときに渡す)
                code.put(&[0x48, 0x89, 0xC2]);
            },
            tail,
        )
    }

    /// `nextEventMatchingMask:untilDate:inMode:dequeue:`。頼みをホストに渡し、ホストが送るもの (起動の知らせやタイマーの動作) を
    /// 送ってから聞き直すことをくり返して、答えのイベントを返す。
    pub(super) fn awaiting(&mut self) -> u64 {
        self.looping(Method::Events(EventMethod::Next), Sending::Await)
    }

    /// `first` で頼みを渡し、`then` で次に送るものを聞いて送ることを、無くなるまでくり返して、RDX の答えを返す関数。
    /// 送った先の答えは、次に聞くときに RDX で渡す。
    pub(super) fn looping(&mut self, first: Method, then: Sending) -> u64 {
        let at = self.code.begin();
        // push rbx ; mov r10, rcx
        self.code.put(&[0x53, 0x49, 0x89, 0xCA]);
        self.code.host(Call::App(first));
        // 次を聞き (7 バイト)、test rax, rax ; jz 抜ける ; call r11 ; mov rdx, rax ; jmp 次を聞く
        self.code.host(Call::App(Method::Sending(then)));
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x08, 0x41, 0xFF, 0xD3, 0x48, 0x89, 0xC2, 0xEB, 0xEC]);
        // mov rax, rdx ; pop rbx ; ret
        self.code.put(&[0x48, 0x89, 0xD0, 0x5B, 0xC3]);
        at
    }

    /// `NSApplicationMain`: `shared` でアプリを作り、`first` で主の nib を読み始めて `then` の送るものを送り、`run` でアプリを
    /// 走らせる。戻れば `exit` で 0 で終える (macOS の `NSApplicationMain` は戻らない)。
    pub(super) fn main(&mut self, steps: Main) -> u64 {
        let at = self.code.begin();
        // push rbx
        self.code.put(&[0x53]);
        // mov rdi, imm64 (`+sharedApplication` はクラス `NSApplication` に送る)
        self.code.put(&[0x48, 0xBF]);
        self.code.put(&steps.application.to_le_bytes());
        self.code.call(steps.shared);
        // mov rbx, rax
        self.code.put(&[0x48, 0x89, 0xC3]);
        self.code.host(Call::App(steps.first));
        // 次を聞き (7 バイト)、test rax, rax ; jz 抜ける ; call r11 ; mov rdx, rax ; jmp 次を聞く
        self.code.host(Call::App(Method::Sending(steps.then)));
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x08, 0x41, 0xFF, 0xD3, 0x48, 0x89, 0xC2, 0xEB, 0xEC]);
        // mov rdi, rbx
        self.code.put(&[0x48, 0x89, 0xDF]);
        self.code.call(steps.run);
        // xor edi, edi
        self.code.put(&[0x31, 0xFF]);
        self.code.call(steps.exit);
        at
    }

    /// `postNotificationName:object:`。配る先をホストに決めさせてから、一つずつ送る関数。
    pub(super) fn posting(&mut self) -> u64 {
        let at = self.code.begin();
        // push rbx ; mov r10, rcx
        self.code.put(&[0x53, 0x49, 0x89, 0xCA]);
        self.code.host(Call::App(Method::Center(CenterMethod::Post)));
        // 次を聞き (7 バイト)、test rax, rax ; jz 抜ける ; call r11 ; jmp 次を聞く
        self.code.host(Call::App(Method::Sending(Sending::Post)));
        self.code.put(&[0x48, 0x85, 0xC0, 0x74, 0x05, 0x41, 0xFF, 0xD3, 0xEB, 0xEF]);
        // pop rbx ; ret
        self.code.put(&[0x5B, 0xC3]);
        at
    }
}
