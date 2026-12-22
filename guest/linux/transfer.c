// 読み書きの失敗と、途中までの転送を一つ試す。答えを標準出力に、転送したものを標準エラーか標準出力に書く。
#include "linux.h"

struct piece { u32 at, len; };

int start(u32 *stack) {
    const char *name = ((char **)(stack + 1))[1];
    // 三ページ読み書きできて、その後ろは対応の無い範囲。
    u32 pages = (u32)call5(SYS_mmap2, 0, 0x4000, 3, 0x22, (u32)-1);
    if (call3(SYS_munmap, pages + 0x3000, 0x1000, 0)) return 1;
    for (u32 i = 0; i < 0x3000; i++) ((u8 *)pages)[i] = (u8)(i * 7 + (i >> 8));
    struct piece pieces[4] = {{pages, 5}, {0, 0}, {pages + 100, 4096}, {pages + 0x2ff0, 0x20}};
    int answer = 0;
    if (same(name, "write-over-end")) answer = call3(SYS_write, 2, pages + 0x800, 0x3000);
    if (same(name, "write-short-over-end")) answer = call3(SYS_write, 2, pages + 0x2ff0, 0x20);
    if (same(name, "write-nowhere")) answer = call3(SYS_write, 2, 16, 1);
    if (same(name, "write-nothing-nowhere")) answer = call3(SYS_write, 2, 16, 0);
    if (same(name, "write-input")) answer = call3(SYS_write, 0, pages, 1);
    if (same(name, "write-closed")) answer = call3(SYS_write, 77, pages, 1);
    if (same(name, "writev")) answer = call3(SYS_writev, 2, (u32)pieces, 3);
    if (same(name, "writev-over-end")) answer = call3(SYS_writev, 2, (u32)pieces, 4);
    if (same(name, "writev-none")) answer = call3(SYS_writev, 2, 0, 0);
    if (same(name, "writev-many")) answer = call3(SYS_writev, 2, pages, 1025);
    if (same(name, "writev-negative-count")) answer = call3(SYS_writev, 2, pages, 0x80000000);
    if (same(name, "writev-negative-len")) {
        pieces[1].len = 0x80000000;
        answer = call3(SYS_writev, 2, (u32)pieces, 2);
    }
    if (same(name, "writev-nowhere")) answer = call3(SYS_writev, 2, 16, 1);
    if (same(name, "writev-closed")) answer = call3(SYS_writev, 77, 16, 1025);
    if (same(name, "readv-output")) answer = call3(SYS_readv, 1, (u32)pieces, 1);
    if (same(name, "readv")) answer = call3(SYS_readv, 0, (u32)pieces, 3);
    if (same(name, "read-over-end")) answer = call3(SYS_read, 0, pages + 0x1800, 0x3000);
    if (same(name, "read-short-over-end")) answer = call3(SYS_read, 0, pages + 0x2ff0, 0x20);
    if (same(name, "read-nowhere")) answer = call3(SYS_read, 0, 16, 1);
    if (same(name, "read-nothing-nowhere")) answer = call3(SYS_read, 0, 16, 0);
    if (same(name, "read-output")) answer = call3(SYS_read, 1, pages, 1);
    if (same(name, "read-to-end")) {
        while ((answer = call3(SYS_read, 0, pages, 0x3000)) > 0) {}
        hex("again", (u32)call3(SYS_read, 0, 16, 1));
    }
    hex("answer", (u32)answer);
    int rest = call3(SYS_read, 0, pages, 64);
    hex("rest", (u32)rest);
    if (rest > 0) put((void *)pages, (u32)rest);
    put((void *)pages, 0x3000);
    return 0;
}
