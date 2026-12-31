// 読み書きの失敗と、途中までの転送を一つ試す。答えを標準出力に、転送したものを標準エラーか標準出力に書く。
#include "linux.h"

struct piece { word at, len; };

// 符号つきの番地の幅で負になる、最も小さい値。
#define NEGATIVE ((word)1 << (sizeof(word) * 8 - 1))

int start(word *stack) {
    const char *name = ((char **)(stack + 1))[1];
    // 三ページ読み書きできて、その後ろは対応の無い範囲。
    word pages = map(0, 0x4000, 3, 0x22, (word)-1);
    if (call3(SYS_munmap, pages + 0x3000, 0x1000, 0)) return 1;
    for (u32 i = 0; i < 0x3000; i++) ((u8 *)pages)[i] = (u8)(i * 7 + (i >> 8));
    struct piece pieces[4] = {{pages, 5}, {0, 0}, {pages + 100, 4096}, {pages + 0x2ff0, 0x20}};
    sword answer = 0;
    if (same(name, "write-over-end")) answer = call3(SYS_write, 2, pages + 0x800, 0x3000);
    if (same(name, "write-short-over-end")) answer = call3(SYS_write, 2, pages + 0x2ff0, 0x20);
    if (same(name, "write-nowhere")) answer = call3(SYS_write, 2, 16, 1);
    if (same(name, "write-nothing-nowhere")) answer = call3(SYS_write, 2, 16, 0);
    if (same(name, "write-input")) answer = call3(SYS_write, 0, pages, 1);
    if (same(name, "write-closed")) answer = call3(SYS_write, 77, pages, 1);
    if (same(name, "writev")) answer = call3(SYS_writev, 2, (word)pieces, 3);
    if (same(name, "writev-over-end")) answer = call3(SYS_writev, 2, (word)pieces, 4);
    if (same(name, "writev-none")) answer = call3(SYS_writev, 2, 0, 0);
    if (same(name, "writev-many")) answer = call3(SYS_writev, 2, pages, 1025);
    if (same(name, "writev-negative-count")) answer = call3(SYS_writev, 2, pages, NEGATIVE);
    if (same(name, "writev-negative-len")) {
        pieces[1].len = NEGATIVE;
        answer = call3(SYS_writev, 2, (word)pieces, 2);
    }
    if (same(name, "writev-nowhere")) answer = call3(SYS_writev, 2, 16, 1);
    if (same(name, "writev-closed")) answer = call3(SYS_writev, 77, 16, 1025);
    if (same(name, "readv-output")) answer = call3(SYS_readv, 1, (word)pieces, 1);
    if (same(name, "readv")) answer = call3(SYS_readv, 0, (word)pieces, 3);
    if (same(name, "read-over-end")) answer = call3(SYS_read, 0, pages + 0x1800, 0x3000);
    if (same(name, "read-short-over-end")) answer = call3(SYS_read, 0, pages + 0x2ff0, 0x20);
    if (same(name, "read-nowhere")) answer = call3(SYS_read, 0, 16, 1);
    if (same(name, "read-nothing-nowhere")) answer = call3(SYS_read, 0, 16, 0);
    if (same(name, "read-output")) answer = call3(SYS_read, 1, pages, 1);
    if (same(name, "read-to-end")) {
        while ((answer = call3(SYS_read, 0, pages, 0x3000)) > 0) {}
        hex("again", (word)call3(SYS_read, 0, 16, 1));
    }
#ifndef __i386__
    // 利用者の番地の終わりを越える範囲と、上のバイトに印の付いた番地は、写す前に断られる。
#ifdef __x86_64__
    const word end = 0x7ffffffff000, tag = (word)0x5a << 56;
#else
    const word end = (word)1 << 48, tag = (word)0x5a << 56;
#endif
    if (same(name, "write-past")) answer = call3(SYS_write, 2, end - 16, 17);
    if (same(name, "write-nothing-past")) answer = call3(SYS_write, 2, end + 1, 0);
    if (same(name, "write-to-last")) answer = call3(SYS_write, 2, end - 8, 8);
    if (same(name, "write-tagged")) answer = call3(SYS_write, 2, pages | tag, 4);
    if (same(name, "write-wrapping")) answer = call3(SYS_write, 2, pages, (word)-1);
    if (same(name, "read-past")) answer = call3(SYS_read, 0, pages, end);
    if (same(name, "read-nothing-past")) answer = call3(SYS_read, 0, end + 1, 0);
    if (same(name, "read-tagged")) answer = call3(SYS_read, 0, pages | tag, 4);
    if (same(name, "read-wrapping")) answer = call3(SYS_read, 0, (word)-8, 16);
    if (same(name, "writev-past")) pieces[1] = (struct piece){end, 1}, answer = call3(SYS_writev, 2, (word)pieces, 3);
    if (same(name, "writev-past-alone")) pieces[0] = (struct piece){end - 1, 2}, answer = call3(SYS_writev, 2, (word)pieces, 1);
    // 一つだけの並びは、長さを一度に読み書きできる上限で切ってから確かめられる。
    if (same(name, "writev-long-alone")) pieces[0].len = end, answer = call3(SYS_writev, 2, (word)pieces, 1);
    if (same(name, "writev-long")) pieces[0].len = end, answer = call3(SYS_writev, 2, (word)pieces, 2);
    if (same(name, "readv-past")) pieces[2] = (struct piece){end, 0}, answer = call3(SYS_readv, 0, (word)pieces, 3);
    if (same(name, "random-past")) answer = call3(SYS_getrandom, end - 4, 8, 0);
    if (same(name, "random-wrapping")) answer = call3(SYS_getrandom, (word)-4, 8, 0);
    if (same(name, "uname-past")) answer = call3(SYS_uname, end - 200, 0, 0);
    if (same(name, "uname-tagged")) answer = call3(SYS_uname, pages | tag, 0, 0);
#endif
    hex("answer", (word)answer);
    sword rest = call3(SYS_read, 0, pages, 64);
    hex("rest", (word)rest);
    if (rest > 0) put((void *)pages, (word)rest);
    put((void *)pages, 0x3000);
    return 0;
}
