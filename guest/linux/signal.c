// 標準入力の操作の並び (40 バイトずつ: 種類と九つの引数) を順に行い、シグナルの設定と poll の答えと、書かれた並びを書く。
#include "linux.h"

enum { PAGE = 4096 };

struct op { u32 kind, number, new, old, words[5], len; };
struct pollfd { u32 fd; unsigned short events, returned; };

// 別のスタックの先頭に選んだ、今のスタックの番地。スタックの番地はカーネルの版で違うので、書くときは名前に替える。
static u32 below;

// 使える一ページ。次のページは使えない。
static u32 page;

// 並びを置く所の番号の番地: 無し、ページの中、触れられない所、ページの終わりを跨ぐ所。
static u32 place(u32 which) {
    switch (which) {
    case 0: return 0;
    case 1: return page + 0x100;
    case 2: return page + 0x200;
    case 3: return page + PAGE - 8;
    default: return 16;
    }
}

static void fill(u32 at, const u32 *words, u32 count) {
    for (u32 i = 0; i < count; i++)
        if (at >= page && at + i * 4 < page + PAGE) ((volatile u32 *)at)[i] = words ? words[i] : 0xaaaaaaaa;
}

static void show(u32 at, u32 count) {
    for (u32 i = 0; i < count; i++)
        if (at >= page && at + i * 4 < page + PAGE) {
            u32 word = ((volatile u32 *)at)[i];
            hex("word", below && word == below ? 0x57ac57ac : word);
        }
}

int start(u32 *stack) {
    drop_vdso(stack);
    static struct op ops[64];
    static struct pollfd watched[1025];
    u32 len = 0;
    for (;;) {
        int got = call3(SYS_read, 0, (u32)ops + len, sizeof ops - len);
        if (got < 0) return 1;
        if (got == 0) break;
        len += (u32)got;
    }
    page = (u32)call5(SYS_mmap2, 0, 2 * PAGE, 3, 0x22, 0xffffffff);
    call3(SYS_munmap, page + PAGE, PAGE, 0);
    for (struct op *op = ops; (u32)(op + 1) <= (u32)ops + len; op++) {
        u32 new = place(op->new), old = place(op->old), answer = 0;
        // 別のスタックの先頭として、今のスタックの一ページ下を選べる。
        if (op->kind == 2 && op->words[0] == 0xffffffff) op->words[0] = below = (u32)&new - PAGE;
        fill(old, 0, 5);
        if (op->kind < 3) fill(new, op->words, op->kind == 0 ? 5 : op->kind == 1 ? 2 : 3);
        switch (op->kind) {
        case 0: answer = (u32)call4(SYS_rt_sigaction, op->number, new, old, op->len); break;
        case 1: answer = (u32)call4(SYS_rt_sigprocmask, op->number, new, old, op->len); break;
        case 2: answer = (u32)call3(SYS_sigaltstack, new, old, 0); break;
        case 3:
            for (u32 i = 0; i < 1025; i++) watched[i] = (struct pollfd){ 0xffffffff, 0xffff, 0x5555 };
            for (u32 i = 0; i < 2; i++) watched[i] = (struct pollfd){ op->words[2 * i], (unsigned short)op->words[2 * i + 1], 0x5555 };
            answer = (u32)call3(SYS_poll, op->new ? new : (u32)watched, op->number, op->len);
            for (u32 i = 0; i < 3; i++) hex("returned", watched[i].returned);
            break;
        case 4: hex("read", *(volatile u32 *)16); break;
        }
        hex("answer", answer);
        if (op->kind < 3) show(old, 5);
    }
    return 0;
}
