/*
 * 構造化例外 (SEH) の縦断シナリオの共通部分: 例外の記録と CONTEXT (x86) の形、FS:[0] の例外ハンドラの
 * 連なりへの登録、ハンドラからの抜け出し (RtlUnwind の後で登録した所へ戻る)。
 *
 * C のランタイムを使わない (msvcrt.dll を読み込まない)。__try は使わず、登録を手で積む。
 */
#ifndef SAKE_GUEST_SEH_H
#define SAKE_GUEST_SEH_H

#include "out.h"

typedef struct ExceptionRecord {
    DWORD code;
    DWORD flags;
    struct ExceptionRecord *record;
    void *address;
    DWORD params;
    DWORD info[15];
} ExceptionRecord;

typedef struct {
    DWORD control;
    DWORD status;
    DWORD tags;
    DWORD error_offset;
    DWORD error_selector;
    DWORD data_offset;
    DWORD data_selector;
    unsigned char registers[80];
    DWORD cr0_npx;
} FloatSave;

typedef struct {
    DWORD flags;
    DWORD dr[6];
    FloatSave fpu;
    DWORD gs, fs, es, ds;
    DWORD edi, esi, ebx, edx, ecx, eax;
    DWORD ebp, eip, cs, eflags, esp, ss;
    unsigned char extended[512];
} Context;

typedef struct {
    ExceptionRecord *record;
    Context *context;
} Pointers;

/* 例外ハンドラの連なりの一つ。next と handler が Windows の EXCEPTION_REGISTRATION_RECORD で、
 * 残りは抜け出す所 (登録した時の ESP・EBP と戻る先)。 */
typedef struct Registration {
    struct Registration *next;
    void *handler;
    DWORD esp;
    DWORD ebp;
    DWORD landing;
} Registration;

typedef int(__cdecl *Handler)(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher);
typedef long(WINAPI *Filter)(Pointers *pointers);

/*
 * 登録のハンドラを直に呼ぶ: Windows の ntdll の中のハンドラ (入れ子の登録や底の登録) は呼ぶ側で引数を
 * 片付けるとは限らないので、ESP を EBP に取っておいて戻す (RtlpExecuteHandler2 と同じ)。EBX・ESI・EDI も保つ。
 */
int __cdecl call_handler(void *handler, ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher);
__asm__(".text\n"
        ".globl _call_handler\n"
        "_call_handler:\n\t"
        "pushl %ebp\n\t"
        "movl %esp, %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "pushl 24(%ebp)\n\t"
        "pushl 20(%ebp)\n\t"
        "pushl 16(%ebp)\n\t"
        "pushl 12(%ebp)\n\t"
        "call *8(%ebp)\n\t"
        "leal -12(%ebp), %esp\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

#define CONTINUE_EXECUTION 0
#define CONTINUE_SEARCH 1
#define EXCEPTION_NONCONTINUABLE 1u
#define EXCEPTION_EXECUTE_HANDLER 1
#define EXCEPTION_CONTINUE_EXECUTION (-1)

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);
/* void を返す関数だが、EAX (ReturnValue) を見るため DWORD として宣言する。 */
IMPORT DWORD WINAPI RtlUnwind(Registration *target, void *target_ip, ExceptionRecord *record, DWORD value);
IMPORT Filter WINAPI SetUnhandledExceptionFilter(Filter filter);

static inline Registration *head(void) {
    Registration *frame;
    __asm__ volatile("movl %%fs:0, %0" : "=r"(frame));
    return frame;
}

static inline void set_head(Registration *frame) {
    __asm__ volatile("movl %0, %%fs:0" : : "r"(frame) : "memory");
}

/* 連なりへ frame を積んで body を呼ぶ。ふつうに戻れば 0、ハンドラが resume_at で抜け出せば 1。
 * どちらでも frame を連なりから外してから返す。 */
static inline __attribute__((noinline)) DWORD attempt(Registration *frame, Handler handler, void (*body)(void)) {
    DWORD escaped;
    Registration *volatile kept = frame;
    frame->handler = (void *)handler;
    __asm__ volatile(
        "movl %%esp, 8(%%esi)\n\t"
        "movl %%ebp, 12(%%esi)\n\t"
        "movl $1f, 16(%%esi)\n\t"
        "movl %%fs:0, %%eax\n\t"
        "movl %%eax, 0(%%esi)\n\t"
        "movl %%esi, %%fs:0\n\t"
        "call *%%edi\n\t"
        "xorl %%eax, %%eax\n"
        "1:\n\t"
        : "=a"(escaped), "+S"(frame), "+D"(body)
        :
        : "ebx", "ecx", "edx", "memory", "cc");
    set_head(kept->next);
    return escaped;
}

/* ハンドラの中から、frame を積んだ attempt へ 1 で戻る (先に RtlUnwind で frame より内側を外しておく)。 */
static inline __attribute__((noreturn)) void resume_at(Registration *frame) {
    __asm__ volatile(
        "movl 8(%0), %%esp\n\t"
        "movl 12(%0), %%ebp\n\t"
        "movl $1, %%eax\n\t"
        "jmp *16(%0)"
        :
        : "c"(frame)
        : "memory");
    __builtin_unreachable();
}

#endif
