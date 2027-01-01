#include "out.h"

/* msvcrt の _beginthread と _endthread: 返すハンドル、開始関数の引数、終了コード、終わった後のハンドル、開始関数が
 * NULL の時の答え。 */

typedef SIZE_T THREAD;
IMPORT THREAD __cdecl _beginthread(void(__cdecl *start)(void *), unsigned int stack, void *argument);
IMPORT void __cdecl _endthread(void);
IMPORT int *__cdecl _errno(void);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, const char *name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE source, HANDLE to, HANDLE *target, DWORD access, BOOL inherit, DWORD options);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);

#define SAME_ACCESS 2u

static HANDLE ready;
static HANDLE own;
static DWORD given;
static DWORD ended_early;

static void __cdecl body(void *argument) {
    given = (DWORD)(SIZE_T)argument;
    DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &own, 0, FALSE, SAME_ACCESS);
    SetEvent(ready);
    if (given == 2) {
        _endthread();
        ended_early = 0;
    }
}

static void run(DWORD number) {
    DWORD code = 0xCCCCCCCCu;
    THREAD made;
    given = 0;
    ended_early = 1;
    ready = CreateEventA(NULL, TRUE, FALSE, NULL);
    SetLastError(0x1234);
    made = _beginthread(body, 0, (void *)(SIZE_T)number);
    line("  made", made != 0 && made != (THREAD)-1);
    WaitForSingleObject(ready, 5000);
    line("  argument", given);
    line("  wait", WaitForSingleObject(own, 5000));
    GetExitCodeThread(own, &code);
    line("  code", code);
    line("  stopped", ended_early);
    SetLastError(0);
    line("  closed", WaitForSingleObject((HANDLE)made, 0));
    line("  error", GetLastError());
    CloseHandle(own);
    CloseHandle(ready);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("returns\r\n");
    run(1);
    put("ends\r\n");
    run(2);
    put("no start\r\n");
    *_errno() = 0;
    SetLastError(0x1234);
    line("  made", (DWORD)_beginthread(NULL, 0, NULL));
    line("  errno", (DWORD)*_errno());
    line("  error", GetLastError());
    ExitProcess(42);
}
