// 標準入力の操作の並び (24 バイトずつ: 種類と五つの引数) を順に行い、答えと、触れたページの様子を書く。
#include "linux.h"

struct op { u32 kind, a, b, c, d, e; };

int start(u32 *stack) {
    drop_vdso(stack);
    static struct op ops[64];
    u32 len = 0;
    for (;;) {
        int got = call3(SYS_read, 0, (u32)ops + len, sizeof ops - len);
        if (got < 0) return 1;
        if (got == 0) break;
        len += (u32)got;
    }
    u32 first_break = (u32)call3(SYS_brk, 0, 0, 0);
    hex("break", first_break);
    for (struct op *op = ops; (u32)(op + 1) <= (u32)ops + len; op++) {
        u32 answer = 0;
        switch (op->kind) {
        case 0: answer = (u32)call5(SYS_mmap2, op->a, op->b, op->c, op->d, op->e); break;
        case 1: answer = (u32)call3(SYS_munmap, op->a, op->b, 0); break;
        case 2: answer = (u32)call3(SYS_mprotect, op->a, op->b, op->c); break;
        case 3: answer = (u32)call3(SYS_brk, first_break + op->a, 0, 0); break;
        // 読めるか: 空の書き先として渡し、EFAULT かどうかを見る (標準エラーは比べる)。
        case 4: answer = (u32)call3(SYS_write, 2, op->a, 1); break;
        // 書けるか: uname の書き先にして確かめる。
        case 5: answer = (u32)call3(SYS_uname, op->a, 0, 0); break;
        }
        hex("answer", answer);
    }
    return 0;
}
