// 標準入力の操作の並び (番地の幅の十の語ずつ: 種類と九つの引数) を順に行い、シグナルの設定と poll の答えと、書かれた並びを書く。
#include "linux.h"

// 動作と、止めるシグナルの並びの語の数。
enum { PAGE = 4096, MASK = 8 / sizeof(word), ACTION = 3 + MASK };

struct op { word kind, number, new, old, words[5], len; };
struct pollfd { u32 fd; unsigned short events, returned; };

// 別のスタックの先頭に選んだ、今のスタックの番地。スタックの番地はカーネルの版で違うので、書くときは名前に替える。
static word below;

// 使える一ページ。次のページは使えない。
static word page;

// 並びを置く所の番号の番地: 無し、ページの中、触れられない所、ページの終わりを跨ぐ所。
static word place(word which) {
    switch (which) {
    case 0: return 0;
    case 1: return page + 0x100;
    case 2: return page + 0x200;
    case 3: return page + PAGE - 8;
    default: return 16;
    }
}

static void fill(word at, const word *words, u32 count) {
    for (u32 i = 0; i < count; i++)
        if (at >= page && at + i * sizeof(word) < page + PAGE) ((volatile word *)at)[i] = words ? words[i] : (word)0xaaaaaaaaaaaaaaaa;
}

static void show(word at, u32 count) {
    for (u32 i = 0; i < count; i++)
        if (at >= page && at + i * sizeof(word) < page + PAGE) {
            word seen = ((volatile word *)at)[i];
            hex("word", below && seen == below ? 0x57ac57ac : seen);
        }
}

// poll。ミリ秒の `limit` は、下の 32 ビットが負なら限りなし。
static sword wait_for(word at, word count, word limit) {
#ifdef __aarch64__
    word time[2] = {(u32)limit / 1000, (u32)limit % 1000 * 1000000};
    return call5(SYS_ppoll, at, count, (int)(u32)limit < 0 ? 0 : (word)time, 0, 0);
#else
    return call3(SYS_poll, at, count, limit);
#endif
}

int start(word *stack) {
    drop_vdso(stack);
    static struct op ops[64];
    static struct pollfd watched[1025];
    word len = 0;
    for (;;) {
        sword got = call3(SYS_read, 0, (word)ops + len, sizeof ops - len);
        if (got < 0) return 1;
        if (got == 0) break;
        len += (word)got;
    }
    page = map(0, 2 * PAGE, 3, 0x22, (word)-1);
    call3(SYS_munmap, page + PAGE, PAGE, 0);
    for (struct op *op = ops; (word)(op + 1) <= (word)ops + len; op++) {
        word new = place(op->new), old = place(op->old), answer = 0;
        // 別のスタックの先頭として、今のスタックの一ページ下を選べる。
        if (op->kind == 2 && op->words[0] == (word)-1) op->words[0] = below = (word)&new - PAGE;
        fill(old, 0, 5);
        if (op->kind < 3) fill(new, op->words, op->kind == 0 ? ACTION : op->kind == 1 ? MASK : 3);
        switch (op->kind) {
        case 0: answer = (word)call4(SYS_rt_sigaction, op->number, new, old, op->len); break;
        case 1: answer = (word)call4(SYS_rt_sigprocmask, op->number, new, old, op->len); break;
        case 2: answer = (word)call3(SYS_sigaltstack, new, old, 0); break;
        case 3:
            for (u32 i = 0; i < 1025; i++) watched[i] = (struct pollfd){ 0xffffffff, 0xffff, 0x5555 };
            for (u32 i = 0; i < 2; i++) watched[i] = (struct pollfd){ (u32)op->words[2 * i], (unsigned short)op->words[2 * i + 1], 0x5555 };
            answer = (word)wait_for(op->new ? new : (word)watched, op->number, op->len);
            for (u32 i = 0; i < 3; i++) hex("returned", watched[i].returned);
            break;
        case 4: hex("read", *(volatile u32 *)16); break;
        }
        hex("answer", answer);
        if (op->kind < 3) show(old, 5);
    }
    return 0;
}
