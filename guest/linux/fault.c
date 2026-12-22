// 引数の名前の失敗を一つ起こす。何も起きなければ 0 で終わる。
#include "linux.h"

static volatile u32 zero;
static const u32 constant = 7;

__attribute__((noinline)) static u32 deep(u32 depth) {
    volatile char frame[4000];
    frame[0] = (char)depth;
    return depth ? deep(depth - 1) + (u32)frame[0] : 0;
}

int start(u32 *stack) {
    const char *name = ((char **)(stack + 1))[1];
    if (same(name, "read-null")) return *(volatile int *)zero;
    if (same(name, "write-constant")) *(volatile u32 *)&constant = 1;
    if (same(name, "run-stack")) {
        u8 code = 0xc3;
        __asm__ volatile("call *%0" : : "r"(&code), "m"(code));
    }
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
    if (same(name, "deep")) return deep(1900) == 1;
    if (same(name, "endless")) return (int)deep(0xffffffff);
    if (same(name, "far-below-stack")) *(volatile u32 *)((u32)stack - 0x400000) = 1;
    if (same(name, "beyond-stack-limit")) *(volatile u32 *)((u32)stack - 0x900000) = 1;
    if (same(name, "call-into-growth")) return call3(SYS_uname, (u32)stack - 0x100000, 0, 0);
    if (same(name, "exit")) call3(SYS_exit, 0x1234, 0, 0);
    return 0;
}
