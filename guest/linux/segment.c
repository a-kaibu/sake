// 標準入力の操作の並び (24 バイトずつ: 種類と五つの引数) を順に行い、記述子とセグメントレジスタの様子を書く。
// 基底は data からの差で渡し、差で書く。
#include "linux.h"

struct op { u32 kind, a, b, c, d, e; };

static u32 data[64];

static void registers(void) {
    u32 es, cs, ss, ds, fs, gs;
    __asm__("mov %%es, %0\n mov %%cs, %1\n mov %%ss, %2" : "=r"(es), "=r"(cs), "=r"(ss));
    __asm__("mov %%ds, %0\n mov %%fs, %1\n mov %%gs, %2" : "=r"(ds), "=r"(fs), "=r"(gs));
    hex("es-cs", es << 16 | cs);
    hex("ss-ds", ss << 16 | ds);
    hex("fs-gs", fs << 16 | gs);
}

int start(word *stack) {
    (void)stack;
    static struct op ops[64];
    u32 len = 0;
    for (;;) {
        int got = call3(SYS_read, 0, (u32)ops + len, sizeof ops - len);
        if (got < 0) return 1;
        if (got == 0) break;
        len += (u32)got;
    }
    for (u32 i = 0; i < 64; i++) data[i] = 0x1000 + i;
    registers();
    // 書く幅: レジスタは 32 ビットまで 0 で広がり、16 ビットの接頭辞は下の 16 ビットだけ、メモリは 16 ビットだけ。
    u32 wide = 0xffffffff, narrow = 0xffffffff, memory = 0xffffffff;
    __asm__("mov %%ds, %0" : "=r"(wide));
    __asm__("movw %%ds, %w0" : "+r"(narrow));
    __asm__("movw %%ds, %0" : "+m"(memory));
    hex("wide", wide);
    hex("narrow", narrow);
    hex("memory", memory);
    for (struct op *op = ops; (u32)(op + 1) <= (u32)ops + len; op++) {
        u32 value = 0;
        switch (op->kind) {
        // set_thread_area。e が 1 なら基底をそのまま使う (0 の基底を試す)。
        case 0: {
            u32 desc[4] = { op->a, op->e ? op->b : (u32)data + op->b, op->c, op->d };
            hex("set", (u32)call3(SYS_set_thread_area, (u32)desc, 0, 0));
            hex("entry", desc[0]);
            break;
        }
        case 1: {
            u32 desc[4] = { op->a, 1, 2, 0xffffffff };
            hex("get", (u32)call3(SYS_get_thread_area, (u32)desc, 0, 0));
            hex("base", desc[1] ? desc[1] - (u32)data : 0);
            hex("limit", desc[2]);
            hex("flags", desc[3]);
            break;
        }
        case 2: __asm__ volatile("mov %0, %%fs" : : "r"(op->a)); break;
        case 3: __asm__ volatile("movw %0, %%gs" : : "m"(op->a)); break;
        case 4: __asm__ volatile("mov %0, %%ds" : : "r"(op->a)); break;
        case 5: __asm__ volatile("mov %0, %%es" : : "r"(op->a)); break;
        case 6: __asm__ volatile("mov %0, %%ss" : : "r"(op->a)); break;
        // 空のセグメントを通すと、触れられる番地でも #GP になる。空でなければ基底からの差で読む。
        case 7: __asm__ volatile("mov %%fs:(%1), %0" : "=r"(value) : "r"(op->a)); hex("fs", value); break;
        case 8: __asm__ volatile("mov %%gs:(%1), %0" : "=r"(value) : "r"(op->a)); hex("gs", value); break;
        case 9: __asm__ volatile("mov %%gs:(%1), %0" : "=r"(value) : "r"((u32)data)); hex("gs-data", value); break;
        case 10: __asm__ volatile("movl %1, %%gs:(%0)" : : "r"(op->a), "r"(op->b)); hex("wrote", data[(op->a / 4) & 63]); break;
        // メモリに触れない命令と、繰り返しが 0 回の文字列命令は、空のセグメントでも失敗しない。
        case 11: {
            u32 count = 0, from = 0;
            __asm__ volatile("lea %%gs:4(%1), %0" : "=r"(value) : "r"(op->a));
            __asm__ volatile("rep lodsb %%gs:(%%esi), %%al" : "+c"(count), "+S"(from) : : "eax");
            hex("lea", value);
            break;
        }
        // 触れられない番地の記述子。
        case 12: hex("bad", (u32)call3(op->a ? SYS_get_thread_area : SYS_set_thread_area, op->b, 0, 0)); break;
        }
    }
    registers();
    return 0;
}
