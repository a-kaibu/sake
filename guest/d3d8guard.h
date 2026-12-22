/* 実測の間だけ使う: 仮想関数の呼び出しの中の違反を、答え 0xC0000005 にして続ける。 */
#include "out.h"
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, const char *name);
DWORD guard_save[6];
DWORD guard_target;
DWORD guard_code;
#define GUARD(n, bytes) \
    static __attribute__((naked, unused)) DWORD WINAPI guard_##n(void) { \
        __asm__("movl %ebx, _guard_save\n movl %esi, _guard_save+4\n movl %edi, _guard_save+8\n movl %ebp, _guard_save+12\n" \
                "movl %esp, _guard_save+16\n movl (%esp), %eax\n movl %eax, _guard_save+20\n jmp *_guard_target\n"); \
    } \
    static __attribute__((naked, unused)) void guard_back_##n(void) { \
        __asm__("movl _guard_save, %ebx\n movl _guard_save+4, %esi\n movl _guard_save+8, %edi\n movl _guard_save+12, %ebp\n" \
                "movl _guard_save+16, %esp\n movl _guard_save+20, %eax\n movl %eax, (%esp)\n cld\n movl _guard_code, %eax\n ret $" #bytes "\n"); \
    }
GUARD(CALL0, 4)
GUARD(CALL1, 8)
GUARD(CALL2, 12)
GUARD(CALL3, 16)
GUARD(CALL4, 20)
GUARD(CALL5, 24)
GUARD(CALL6, 28)
GUARD(CALL7, 32)
GUARD(CALL8, 36)
static void (*guard_back)(void);
static LONG WINAPI guard_handler(DWORD **pointers) {
    DWORD *context = pointers[1];
    if ((pointers[0][0] != 0xC0000005u && pointers[0][0] != 0xE06D7363u) || guard_back == NULL || (context[0xB8 / 4] >> 20) == 4) {
        return 0;
    }
    guard_code = pointers[0][0];
    context[0xB8 / 4] = (DWORD)guard_back;
    return -1;
}
static inline void *guard_call(void *target, void (*back)(void), void *thunk) {
    static int ready;
    if (!ready) {
        typedef void *(WINAPI *ADD)(DWORD, void *);
        ready = 1;
        ((ADD)GetProcAddress(GetModuleHandleA("kernel32.dll"), "AddVectoredExceptionHandler"))(1, (void *)guard_handler);
    }
    guard_target = (DWORD)target;
    guard_back = back;
    return thunk;
}
#undef SLOT
#define SLOT(type, object, slot) ((type)guard_call((*(void ***)(object))[slot], guard_back_##type, (void *)guard_##type))
