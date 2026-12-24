/* 時計の割り込みの今の間隔 (NtQueryTimerResolution、100 ナノ秒の単位) を終了コードにする。 */
#include "../win.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef LONG(WINAPI *query_timer)(DWORD *coarsest, DWORD *finest, DWORD *actual);

void entry(void) {
    query_timer query = (query_timer)(void *)GetProcAddress(GetModuleHandleA("ntdll.dll"), "NtQueryTimerResolution");
    DWORD coarsest = 0, finest = 0, actual = 0;
    ExitProcess(query != NULL && query(&coarsest, &finest, &actual) == 0 ? actual : 0);
}
