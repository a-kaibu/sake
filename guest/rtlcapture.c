/*
 * x86 の RtlCaptureContext。呼ぶ直前のレジスタを決めた値にして、CONTEXT のどの欄を何で書くかを記録する。
 * EBP には自分で作った枠 {呼び出し元の EBP, 戻り先} を指させる。
 */
#include "out.h"

IMPORT void WINAPI RtlCaptureContext(void *context);

#define BYTES 0x2CC

unsigned char context[BYTES];
DWORD fake[2] = {0x11223344, 0x55667788};
DWORD wanted_flags;
DWORD after_eax, after_ebx, after_ecx, after_edx, after_esi, after_edi, after_flags;
DWORD before_esp, before_ds, before_cs, before_ss, before_es, before_fs, before_gs;

static DWORD word(unsigned at) {
    return *(DWORD *)(context + at);
}

static void show(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* eflags を wanted_flags にして RtlCaptureContext を呼ぶ。EBP は枠 fake、他の汎用レジスタは決めた値。
 * 呼ぶ間は EBP と ESP が変わるので、値は大域の変数で渡す。 */
static __declspec(noinline) void call(void) {
    __asm__ volatile(
        "pushl %%ebp\n\t"
        "movl %%cs, %%eax\n\t movl %%eax, _before_cs\n\t"
        "movl %%ds, %%eax\n\t movl %%eax, _before_ds\n\t"
        "movl %%ss, %%eax\n\t movl %%eax, _before_ss\n\t"
        "movl %%es, %%eax\n\t movl %%eax, _before_es\n\t"
        "movl %%fs, %%eax\n\t movl %%eax, _before_fs\n\t"
        "movl %%gs, %%eax\n\t movl %%eax, _before_gs\n\t"
        "movl $_fake, %%ebp\n\t"
        "pushl _wanted_flags\n\t"
        "popfl\n\t"
        "movl %%esp, _before_esp\n\t"
        "pushl $_context\n\t"
        "movl $0x0a0a0a0a, %%eax\n\t"
        "movl $0x0b0b0b0b, %%ebx\n\t"
        "movl $0x0c0c0c0c, %%ecx\n\t"
        "movl $0x0d0d0d0d, %%edx\n\t"
        "movl $0x51515151, %%esi\n\t"
        "movl $0x6d6d6d6d, %%edi\n\t"
        "calll *\"__imp__RtlCaptureContext@4\"\n\t"
        "pushfl\n\t"
        "popl _after_flags\n\t"
        "cld\n\t"
        "movl %%eax, _after_eax\n\t"
        "movl %%ebx, _after_ebx\n\t"
        "movl %%ecx, _after_ecx\n\t"
        "movl %%edx, _after_edx\n\t"
        "movl %%esi, _after_esi\n\t"
        "movl %%edi, _after_edi\n\t"
        "popl %%ebp"
        :
        :
        : "eax", "ebx", "ecx", "edx", "esi", "edi", "memory", "cc");
}

static void captured(const char *label, DWORD flags) {
    unsigned i, from = BYTES;
    for (i = 0; i < BYTES; i++) context[i] = 0xCC;
    wanted_flags = flags;
    call();
    put(label);
    put("\r\n written:");
    for (i = 0; i <= BYTES; i++) {
        int written = i < BYTES && context[i] != 0xCC;
        if (written && from == BYTES) from = i;
        if (!written && from != BYTES) {
            show("from", from);
            show("to", i);
            from = BYTES;
        }
    }
    put("\r\n");
    show("flags", word(0));
    show("edi", word(0x9C));
    show("esi", word(0xA0));
    show("ebx", word(0xA4));
    show("edx", word(0xA8));
    show("ecx", word(0xAC));
    show("eax", word(0xB0));
    put("\r\n");
    show("ebp", word(0xB4));
    show("eip", word(0xB8));
    show("eflags", word(0xC0));
    show("esp_is_frame_above", word(0xC4) == (DWORD)(SIZE_T)fake + 8);
    show("esp_is_caller", word(0xC4) == before_esp);
    put("\r\n");
    /* 区画のレジスタは下の 16 ビットだけを書く。 */
    show("gs", word(0x8C) & 0xFFFF);
    show("fs", word(0x90) & 0xFFFF);
    show("es", word(0x94) & 0xFFFF);
    show("ds", word(0x98) & 0xFFFF);
    show("cs", word(0xBC) & 0xFFFF);
    show("ss", word(0xC8) & 0xFFFF);
    put("\r\n after:");
    show("eax_is_frame_above", after_eax == (DWORD)(SIZE_T)fake + 8);
    show("ebx", after_ebx);
    show("ecx", after_ecx);
    show("edx", after_edx);
    show("esi", after_esi);
    show("edi", after_edi);
    show("eflags", after_flags);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    captured("clear", 0x202);
    captured("set", 0x202 | 0xCD5);
    put("rtlcapture: end\r\n");
    ExitProcess(42);
}
