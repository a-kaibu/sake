// 引数の名前の失敗を一つ起こす。何も起きなければ 0 で終わる。
#include "linux.h"

static volatile u32 zero;
static const u32 constant = 7;

__attribute__((noinline)) static u32 deep(u32 depth) {
    volatile char frame[4000];
    frame[0] = (char)depth;
    return depth ? deep(depth - 1) + (u32)frame[0] : 0;
}

int start(word *stack) {
    const char *name = ((char **)(stack + 1))[1];
    if (same(name, "read-null")) return *(volatile int *)(word)zero;
    if (same(name, "write-constant")) *(volatile u32 *)&constant = 1;
    if (same(name, "run-stack")) {
#ifdef __aarch64__
        u32 code = 0xd65f03c0;
        __asm__ volatile("blr %0" : : "r"(&code), "m"(code) : "x30");
#else
        u8 code = 0xc3;
        __asm__ volatile("call *%0" : : "r"(&code), "m"(code));
#endif
    }
#ifdef __aarch64__
    if (same(name, "undefined")) __asm__ volatile("udf #0");
    if (same(name, "breakpoint")) __asm__ volatile("brk #0");
    if (same(name, "breakpoint-1000")) __asm__ volatile("brk #1000");
    if (same(name, "halt")) __asm__ volatile("hlt #0");
    if (same(name, "privileged")) __asm__ volatile("msr daifset, #2");
    if (same(name, "crooked-code")) __asm__ volatile("adr x0, 1f\n add x0, x0, #2\n br x0\n1:" : : : "x0");
    if (same(name, "crooked-stack")) __asm__ volatile("mov x1, sp\n add x0, x1, #8\n mov sp, x0\n ldr x0, [sp]\n mov sp, x1" : : : "x0", "x1", "memory");
    if (same(name, "crooked-exclusive")) {
        // 16 バイトの境をまたぐ (またがなければ、揃っていなくても読める CPU がある: FEAT_LSE2)。
        static u32 words[8] __attribute__((aligned(16)));
        __asm__ volatile("ldaxr w0, [%0]" : : "r"((word)words + 14) : "w0", "memory");
    }
    if (same(name, "tagged")) return *(volatile const u32 *)((word)&constant | 0x5aull << 56) != constant;
    if (same(name, "high")) return *(volatile int *)0xffff000000000000;
    // 割り切れない割り算は無く、0 で割ると 0 になる。
    if (same(name, "divide")) return (int)(({ word q; __asm__ volatile("udiv %0, %1, %2" : "=r"(q) : "r"(1ul), "r"((word)zero)); q; }));
#else
    if (same(name, "divide")) __asm__ volatile("divl %0" : : "r"(zero), "a"(1), "d"(0));
    if (same(name, "divide-overflow")) __asm__ volatile("idivl %0" : : "r"(-1), "a"(0x80000000), "d"(-1));
    if (same(name, "undefined")) __asm__ volatile("ud2");
    if (same(name, "breakpoint")) __asm__ volatile("int3");
    if (same(name, "int-3")) __asm__ volatile(".byte 0xcd, 3");
    if (same(name, "int-4")) __asm__ volatile("int $4");
    if (same(name, "int-81")) __asm__ volatile("int $0x81");
    if (same(name, "halt")) __asm__ volatile("hlt");
    if (same(name, "float-divide")) {
        unsigned short control = 0x37b;
        __asm__ volatile("fldcw %0; fldz; fld1; fdivp; fwait" : : "m"(control) : "st");
    }
#endif
    if (same(name, "deep")) return deep(1900) == 1;
    if (same(name, "endless")) return (int)deep(0xffffffff);
    if (same(name, "far-below-stack")) *(volatile u32 *)((word)stack - 0x400000) = 1;
    if (same(name, "beyond-stack-limit")) *(volatile u32 *)((word)stack - 0x900000) = 1;
    if (same(name, "call-into-growth")) return call3(SYS_uname, (word)stack - 0x100000, 0, 0);
    if (same(name, "exit")) call3(SYS_exit, 0x1234, 0, 0);
    return 0;
}
