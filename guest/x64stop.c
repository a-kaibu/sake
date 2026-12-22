/*
 * x64 から、32 ビットの関数へ写せない使い方と、誰も受けない例外を、コマンド行の最後の文字の一つだけ行う。sake はどれも名前のある理由で
 * 止まる (実機とは比べない)。
 */
#include "out.h"

typedef struct {
    SIZE_T internal[2];
    DWORD offset[2];
    HANDLE event;
} OVERLAPPED;

IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT void WINAPI GetNativeSystemInfo(LPVOID info);

void entry(void) {
    const char *command = GetCommandLineA();
    volatile DWORD none = 0;
    DWORD done = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    switch (command[length(command) - 1]) {
    case 'u': {
        char info[64];
        GetNativeSystemInfo(info);
        break;
    }
    case 'l':
        VirtualAlloc(NULL, 0x140000000ull, MEM_RESERVE, PAGE_READWRITE);
        break;
    case 'k': {
        OVERLAPPED request = {{0, 0}, {0, 0}, NULL};
        WriteFile(out, "x", 1, &done, &request);
        break;
    }
    case 'r':
        done = *(volatile DWORD *)0x10;
        break;
    case 'h':
        done = *(volatile DWORD *)0x100000010ull;
        break;
    case 's':
        __asm__("syscall" : : : "rcx", "r11");
        break;
    case 'v':
        __asm__("vzeroupper");
        break;
    case 'd':
        none = 100 / none;
        break;
    case 'x':
        ((void (*)(void))0x20)();
        break;
    case 'i':
        /* 関数の中の例外は、その中の 32 ビットのハンドラが先に受ける (lstrlenA は 0 を返す)。 */
        ExitProcess((DWORD)lstrlenA((LPCSTR)0x10) + 3);
    }
    /* 最初のスレッドの入口から戻る代わりに、戻り先へ RAX を終了コードにして戻る。 */
    __asm__("movq %gs:0x08, %rcx\n\tmovl $77, %eax\n\tleaq -40(%rcx), %rsp\n\tret");
    __builtin_unreachable();
}
