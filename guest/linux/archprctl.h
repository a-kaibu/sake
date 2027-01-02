// `arch_prctl`。caught.c が descriptorinfo.h の後に取り込む。CPUID を失敗させられるかは機械で違うので、その指示は入れない。

static void arch_controls(void) {
    static const word codes[] = {0, 0x1001, 0x1002, 0x1003, 0x1004, 0x1011, 0x2001, 0x3001, 0x5001, 0x5005};
    for (word i = 0; i < sizeof codes / sizeof codes[0]; i++) line("answer", (word)call3(384, codes[i], 0, 0));
}
