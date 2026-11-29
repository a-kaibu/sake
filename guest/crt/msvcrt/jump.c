#include "internal.h"

/* ---- 非局所の飛び越し (_setjmp3・longjmp) ------------------------------------------------------ */

/* jmp_buf は msvcrt の _JUMP_BUFFER と同じ並び: EBP・EBX・EDI・ESI・ESP・EIP、SEH の登録 (FS:[0])、
 * try の段、印 "VC20"、後始末の関数、その引数 6 個。longjmp は保存した登録が今の FS:[0] と同じとき
 * だけ、レジスタを戻して _setjmp3 の戻り先へ飛ぶ (SEH の枠をまたぐ巻き戻しと C++ の後始末は止める)。 */

typedef struct {
    unsigned long ebp;
    unsigned long ebx;
    unsigned long edi;
    unsigned long esi;
    unsigned long esp;
    unsigned long eip;
    unsigned long registration;
    unsigned long try_level;
    unsigned long cookie;
    unsigned long unwind_function;
    unsigned long unwind_data[6];
} JumpBuffer;

#define JUMP_COOKIE 0x56433230u

/* 呼び出し元のレジスタを保存して 0 を返す。count は後に続く引数 (後始末の関数・try の段) の数。 */
__attribute__((naked)) int _setjmp3(JumpBuffer *buffer, int count, ...) {
    __asm__ volatile(
        "movl 4(%esp), %edx\n"
        "movl %ebp, 0(%edx)\n"
        "movl %ebx, 4(%edx)\n"
        "movl %edi, 8(%edx)\n"
        "movl %esi, 12(%edx)\n"
        "leal 4(%esp), %eax\n"
        "movl %eax, 16(%edx)\n"
        "movl (%esp), %eax\n"
        "movl %eax, 20(%edx)\n"
        "movl %fs:0, %eax\n"
        "movl %eax, 24(%edx)\n"
        "movl $-1, 28(%edx)\n"
        "movl $0x56433230, 32(%edx)\n"
        "movl $0, 36(%edx)\n"
        "movl 8(%esp), %ecx\n"
        "cmpl $1, %ecx\n"
        "jl 1f\n"
        "movl 12(%esp), %eax\n"
        "movl %eax, 36(%edx)\n"
        "cmpl $2, %ecx\n"
        "jl 1f\n"
        "movl 16(%esp), %eax\n"
        "movl %eax, 28(%edx)\n"
        "1:\n"
        "xorl %eax, %eax\n"
        "ret\n");
}

/* 保存したレジスタを戻し、eax を value にして保存した戻り先へ飛ぶ。 */
__attribute__((naked, noreturn)) static void jump_to(JumpBuffer *buffer, int value) {
    __asm__ volatile(
        "movl 4(%esp), %edx\n"
        "movl 8(%esp), %eax\n"
        "movl 0(%edx), %ebp\n"
        "movl 4(%edx), %ebx\n"
        "movl 8(%edx), %edi\n"
        "movl 12(%edx), %esi\n"
        "movl 16(%edx), %esp\n"
        "jmpl *20(%edx)\n");
}

static unsigned long current_registration(void) {
    unsigned long registration;
    __asm__ volatile("movl %%fs:0, %0" : "=r"(registration));
    return registration;
}

void longjmp(JumpBuffer *buffer, int value) {
    if (buffer->registration != current_registration()) {
        CrtUnsupported("longjmp", "SEH の枠をまたぐ longjmp");
    }
    if (buffer->cookie == JUMP_COOKIE && buffer->unwind_function != 0) {
        CrtUnsupported("longjmp", "後始末の関数を持つ jmp_buf (C++ の巻き戻し)");
    }
    jump_to(buffer, value == 0 ? 1 : value);
}
