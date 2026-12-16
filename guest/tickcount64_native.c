/*
 * Native Windows capture for GetTickCount64. No dependence on absolute uptime
 * or reaching a 32-bit wrap: only stable predicate labels are printed.
 */
#include "out.h"
typedef unsigned long long Tick64;
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT Tick64 WINAPI GetTickCount64(void);
IMPORT void WINAPI Sleep(DWORD millis);

void entry(void)
{
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    const DWORD marker = 0x43693u;
    int monotonic = 1, low = 1, last_error = 1;
    Tick64 first, previous;
    SetLastError(marker);
    first = GetTickCount64();
    last_error &= GetLastError() == marker;
    previous = first;
    for (int i = 0; i < 32; ++i) {
        Sleep(2);
        SetLastError(marker);
        Tick64 left = GetTickCount64();
        last_error &= GetLastError() == marker;
        DWORD middle = GetTickCount();
        last_error &= GetLastError() == marker;
        Tick64 right = GetTickCount64();
        last_error &= GetLastError() == marker;
        monotonic &= left >= previous && right >= left;
        /* The old low counter must be inside the two surrounding samples,
         * using unsigned difference so the same property holds at wrap. */
        low &= right >= left && (Tick64)(DWORD)(middle - (DWORD)left) <= right - left;
        previous = right;
    }
    int advances = previous > first;
    put(monotonic ? "monotonic=1\r\n" : "monotonic=0\r\n");
    put(low ? "low_word=1\r\n" : "low_word=0\r\n");
    put(last_error ? "last_error=1\r\n" : "last_error=0\r\n");
    put(advances ? "advances=1\r\n" : "advances=0\r\n");
    ExitProcess(monotonic && low && last_error && advances ? 42 : 1);
}
