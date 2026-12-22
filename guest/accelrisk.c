#include "out.h"
#include "user.h"
IMPORT HANDLE WINAPI CreateAcceleratorTableA(const void *rows, int count);
IMPORT HANDLE WINAPI CreateAcceleratorTableW(const void *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableA(HANDLE table, void *rows, int count);
IMPORT int WINAPI CopyAcceleratorTableW(HANDLE table, void *rows, int count);
static unsigned char rows[6 * 40000];
void entry(void) {
    const char *c = GetCommandLineA();
    HANDLE one;
    DWORD r = 0;
    int n = 0;
    while (c[n]) n++;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    rows[0] = 1; rows[2] = 0x74;
    one = CreateAcceleratorTableW(rows, 2);
    SetLastError(1234);
    switch (c[n - 1]) {
    case 'a': r = (DWORD)(CreateAcceleratorTableA(rows, -1) != NULL); break;
    case 'b': r = (DWORD)(CreateAcceleratorTableW(rows, -1) != NULL); break;
    case 'c': r = (DWORD)(CreateAcceleratorTableA(rows, (int)0x80000000u) != NULL); break;
    case 'd': r = (DWORD)(CreateAcceleratorTableW(rows, (int)0x80000000u) != NULL); break;
    case 'e': r = (DWORD)(CreateAcceleratorTableA(rows, 32767) != NULL); break;
    case 'f': r = (DWORD)(CreateAcceleratorTableA(rows, 32768) != NULL); break;
    case 'g': r = (DWORD)(CreateAcceleratorTableW(rows, 32768) != NULL); break;
    case 'h': r = (DWORD)(CreateAcceleratorTableA(NULL, 2) != NULL); break;
    case 'i': r = (DWORD)(CreateAcceleratorTableW(NULL, 2) != NULL); break;
    case 'j': r = (DWORD)CopyAcceleratorTableA(one, rows, -1); break;
    case 'k': r = (DWORD)CopyAcceleratorTableW(one, rows, -1); break;
    case 'l': r = (DWORD)CopyAcceleratorTableA(one, rows, (int)0x80000000u); break;
    case 'm': r = (DWORD)CopyAcceleratorTableW(one, rows, (int)0x80000000u); break;
    case 'n': r = (DWORD)CopyAcceleratorTableA(one, (void *)0x10, 2); break;
    case 'o': r = (DWORD)CopyAcceleratorTableW(one, (void *)0x10, 2); break;
    case 'p': r = (DWORD)CopyAcceleratorTableA(one, NULL, -1); break;
    case 'q': r = (DWORD)CopyAcceleratorTableW(one, NULL, 2); break;
    case 'r': r = (DWORD)CopyAcceleratorTableA(one, NULL, 1); break;
    }
    line("answer", r);
    line("error", GetLastError());
    line("byte", rows[0]);
    ExitProcess(42);
}
