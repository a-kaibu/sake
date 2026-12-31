// dynamic.c の PT_INTERP に指される動的リンカの役の実行ファイル (番地の決まっていない形)。カーネルが渡したものを書き出して、
// プログラムの入口へ、受け取ったままのスタックで飛ぶ。
#include "linux.h"

// auxv の番号 kind の値 (無ければ 0)。
static word aux(const word *stack, word kind) {
    const word *at = stack + 1 + stack[0] + 1;
    while (*at) at++;
    for (at++; at[0]; at += 2) {
        if (at[0] == kind) return at[1];
    }
    return 0;
}

__attribute__((noreturn)) void enter(word *stack, word entry);
#ifdef __aarch64__
__asm__(".globl enter\nenter:\n mov sp, x0\n mov x2, x1\n mov x0, xzr\n br x2\n");
#elif defined(__x86_64__)
__asm__(".globl enter\nenter:\n mov %rdi, %rsp\n xor %edx, %edx\n jmp *%rsi\n");
#else
__asm__(".globl enter\nenter:\n mov 8(%esp), %eax\n mov 4(%esp), %esp\n xor %edx, %edx\n jmp *%eax\n");
#endif

// このプログラムの先頭 (番地 0 に置いた ELF ヘッダ)。
extern const char __ehdr_start[] __attribute__((visibility("hidden")));

int start(word *stack) {
    hex("base", aux(stack, 7));
    hex("loader at base", (word)__ehdr_start - aux(stack, 7));
    hex("phdr", aux(stack, 3));
    hex("phnum", aux(stack, 5));
    hex("entry", aux(stack, 9));
    hex("brk", (word)call3(SYS_brk, 0, 0, 0));
    enter(stack, aux(stack, 9));
}
