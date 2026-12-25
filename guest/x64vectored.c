/*
 * x64 のベクタ化された例外のハンドラの縦断シナリオ (rg.exe はスタックの不足を知るために一つ足す)。
 *
 * - 読みのアクセス違反と 0 の割り算で、足した順に呼ぶ。先頭は EXCEPTION_CONTINUE_SEARCH (0)、次は CONTEXT の Rip を続ける所に、
 *   Rax を書き換えて EXCEPTION_CONTINUE_EXECUTION (-1) を返す。
 * - CONTEXT の MxCsr と FltSave.MxCsr に違う値を書き、続けた後の MXCSR を読む。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long long QWORD;
typedef LONG(WINAPI *HANDLER)(void *pointers);

IMPORT void *WINAPI AddVectoredExceptionHandler(DWORD first, HANDLER handler);
IMPORT DWORD WINAPI RemoveVectoredExceptionHandler(void *handle);

typedef struct {
    DWORD code;
    DWORD flags;
    void *record;
    QWORD address;
    DWORD count;
    QWORD info[15];
} RECORD;

typedef struct {
    RECORD *record;
    unsigned char *context;
} POINTERS;

static volatile QWORD fault, resume;

static void line64(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(":");
    put_hex((DWORD)value);
    put("\r\n");
}

static DWORD dword_at(const unsigned char *context, DWORD at) {
    return *(const DWORD *)(context + at);
}

static QWORD qword_at(const unsigned char *context, DWORD at) {
    return *(const QWORD *)(context + at);
}

static LONG WINAPI searching(void *pointers) {
    POINTERS *both = (POINTERS *)pointers;
    line("searching.code", both->record->code);
    return 0;
}

static LONG WINAPI continuing(void *pointers) {
    POINTERS *both = (POINTERS *)pointers;
    const RECORD *record = both->record;
    unsigned char *context = both->context;
    DWORD i;
    line("code", record->code);
    line("flags", record->flags);
    line("nested", record->record != NULL);
    line("address.fault", record->address == fault);
    line("count", record->count);
    for (i = 0; i < record->count && i < 15; i++) {
        line64("info", record->info[i]);
    }
    line("context.aligned", ((QWORD)context & 15u) == 0);
    line("context.flags", dword_at(context, 0x30));
    line("context.mxcsr", dword_at(context, 0x34));
    for (i = 0; i < 6; i++) {
        line("segment", *(const unsigned short *)(context + 0x38 + i * 2));
    }
    line("eflags.if", (dword_at(context, 0x44) >> 9) & 1u);
    line64("rbx", qword_at(context, 0x90));
    line64("r12", qword_at(context, 0xD8));
    line("rip.fault", qword_at(context, 0xF8) == fault);
    line("flt.mxcsr", dword_at(context, 0x118));
    *(QWORD *)(context + 0xF8) = resume;
    *(QWORD *)(context + 0x78) = 0x777;
    *(QWORD *)(context + 0x90) = 0x5566;
    *(DWORD *)(context + 0x34) = 0x3F80;
    *(DWORD *)(context + 0x118) = 0x5F80;
    return -1;
}

static DWORD mxcsr(void) {
    DWORD value;
    __asm__ volatile("stmxcsr %0" : "=m"(value));
    return value;
}

static void set_mxcsr(DWORD value) {
    __asm__ volatile("ldmxcsr %0" : : "m"(value));
}

static void read_fault(void) {
    QWORD after, kept;
    __asm__ volatile("lea 1f(%%rip), %%rax\n\t"
                     "mov %%rax, %[resume]\n\t"
                     "lea 2f(%%rip), %%rax\n\t"
                     "mov %%rax, %[fault]\n\t"
                     "mov $0x1122, %%ebx\n\t"
                     "mov $0x3344, %%r12d\n\t"
                     "xor %%eax, %%eax\n"
                     "2:\n\t"
                     "mov 0x10, %%eax\n"
                     "1:\n\t"
                     "mov %%rax, %[after]\n\t"
                     "mov %%rbx, %[kept]"
                     : [resume] "=m"(resume), [fault] "=m"(fault), [after] "=m"(after), [kept] "=m"(kept)
                     :
                     : "rax", "rbx", "r12", "memory", "cc");
    line64("read.rax", after);
    line64("read.rbx", kept);
    line("read.mxcsr", mxcsr());
}

static void divide_fault(void) {
    QWORD after;
    __asm__ volatile("lea 1f(%%rip), %%rax\n\t"
                     "mov %%rax, %[resume]\n\t"
                     "lea 2f(%%rip), %%rax\n\t"
                     "mov %%rax, %[fault]\n\t"
                     "mov $0x99, %%ebx\n\t"
                     "mov $0x88, %%r12d\n\t"
                     "mov $1, %%eax\n\t"
                     "xor %%edx, %%edx\n\t"
                     "xor %%ecx, %%ecx\n"
                     "2:\n\t"
                     "div %%ecx\n"
                     "1:\n\t"
                     "mov %%rax, %[after]"
                     : [resume] "=m"(resume), [fault] "=m"(fault), [after] "=m"(after)
                     :
                     : "rax", "rbx", "rcx", "rdx", "r12", "memory", "cc");
    line64("divide.rax", after);
}

void entry(void) {
    void *first, *second;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64vectored: start\r\n");
    second = AddVectoredExceptionHandler(0, continuing);
    first = AddVectoredExceptionHandler(1, searching);
    line("added", second != NULL && first != NULL && first != second);
    set_mxcsr(0x1F80);
    read_fault();
    set_mxcsr(0x1F80);
    divide_fault();
    line("remove", RemoveVectoredExceptionHandler(first));
    line("remove.again", RemoveVectoredExceptionHandler(first));
    set_mxcsr(0x1F80);
    read_fault();
    put("x64vectored: end\r\n");
    ExitProcess(42);
}
