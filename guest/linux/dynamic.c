// 番地の決まっていない実行ファイル。PT_INTERP があれば loader.c から、無ければカーネルから直に始まる。自分の置かれた所を書く。
#include "linux.h"

extern const char __ehdr_start[] __attribute__((visibility("hidden")));
// 0 で始まるデータ (メモリの部分がファイルの部分より長い区画)。
static volatile u8 zeroed[0x3000];

int start(word *stack) {
    // 引数があれば、それぞれを execve して、断られた理由を書く。最後の引数が入れ替われば、そこで終わる。
    char **arguments = (char **)(stack + 1);
    for (word i = 1; i < stack[0]; i++) {
        char *next[] = {arguments[i], 0};
        hex("execve", (word)call3(SYS_execve, (word)arguments[i], (word)next, (word)(stack + 1 + stack[0] + 1)));
    }
#ifdef __x86_64__
    // 配布されている x86-64 のライブラリが関数の頭に置く ENDBR64 (CET の無い CPU では何もしない)。
    __asm__ volatile("endbr64");
#elif defined(__i386__)
    // 配布されている i386 のライブラリが関数の頭に置く ENDBR32 (CET の無い CPU では何もしない)。
    __asm__ volatile("endbr32");
#endif
    hex("image", (word)__ehdr_start);
    hex("stack", (word)stack[0]);
    zeroed[0x2fff] = 7;
    hex("zeroed", zeroed[0] + zeroed[0x2fff]);
    word top = (word)call3(SYS_brk, 0, 0, 0);
    hex("break", top);
    hex("grown", (word)call3(SYS_brk, top + 0x2000, 0, 0));
    return 42;
}
