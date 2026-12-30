/*
 * x64 のアプリが呼ぶ、名前付きの同期オブジェクトを作る・開く関数 (CreateMutexA/ExA/ExW・OpenMutexA/W、セマフォ、CreateEventExA/W・
 * OpenEventA、待機可能タイマ)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (ハンドル) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI CreateMutexA(void *security, BOOL owned, const char *name);
IMPORT HANDLE WINAPI CreateMutexExA(void *security, const char *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateMutexExW(void *security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, BOOL inherit, const char *name);
IMPORT HANDLE WINAPI OpenMutexW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateSemaphoreA(void *security, LONG first, LONG most, const char *name);
IMPORT HANDLE WINAPI CreateSemaphoreExA(void *security, LONG first, LONG most, const char *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateSemaphoreExW(void *security, LONG first, LONG most, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenSemaphoreA(DWORD access, BOOL inherit, const char *name);
IMPORT HANDLE WINAPI OpenSemaphoreW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI CreateEventExA(void *security, const char *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateEventExW(void *security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, const char *name);
IMPORT HANDLE WINAPI CreateWaitableTimerA(void *security, BOOL manual, const char *name);
IMPORT HANDLE WINAPI CreateWaitableTimerW(void *security, BOOL manual, const WCHAR *name);
IMPORT HANDLE WINAPI CreateWaitableTimerExA(void *security, const char *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI CreateWaitableTimerExW(void *security, const WCHAR *name, DWORD flags, DWORD access);
IMPORT HANDLE WINAPI OpenWaitableTimerA(DWORD access, BOOL inherit, const char *name);
IMPORT HANDLE WINAPI OpenWaitableTimerW(DWORD access, BOOL inherit, const WCHAR *name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);

/* 作った (か開いた) ハンドルがあるかと、そのときの最後のエラー。 */
static void made(const char *name, HANDLE handle) {
    DWORD error = GetLastError();
    line(name, handle != 0);
    line("error", error);
}

/* 開いたハンドルがあるか。開けたときの最後のエラーは比べない。 */
static void opened(const char *name, HANDLE handle) {
    line(name, handle != 0);
}

static void mutexes(void) {
    made("mutex a", CreateMutexA(0, 0, "x64sync.mutex"));
    made("mutex ex a", CreateMutexExA(0, "x64sync.mutex", 0, 0x1F0001));
    made("mutex ex w", CreateMutexExW(0, u"x64sync.mutex", 0, 0x1F0001));
    opened("open a", OpenMutexA(0x1F0001, 0, "x64sync.mutex"));
    opened("open w", OpenMutexW(0x1F0001, 0, u"x64sync.mutex"));
    made("open missing", OpenMutexA(0x1F0001, 0, "x64sync.none"));
}

static void semaphores(void) {
    made("semaphore a", CreateSemaphoreA(0, 1, 2, "x64sync.semaphore"));
    made("semaphore ex a", CreateSemaphoreExA(0, 1, 2, "x64sync.semaphore", 0, 0x1F0003));
    made("semaphore ex w", CreateSemaphoreExW(0, 1, 2, u"x64sync.semaphore", 0, 0x1F0003));
    opened("open a", OpenSemaphoreA(0x1F0003, 0, "x64sync.semaphore"));
    opened("open w", OpenSemaphoreW(0x1F0003, 0, u"x64sync.semaphore"));
    made("open missing", OpenSemaphoreA(0x1F0003, 0, "x64sync.none"));
}

static void events(void) {
    made("event ex a", CreateEventExA(0, "x64sync.event", 0, 0x1F0003));
    made("event ex w", CreateEventExW(0, u"x64sync.event", 0, 0x1F0003));
    opened("open a", OpenEventA(0x1F0003, 0, "x64sync.event"));
    made("open missing", OpenEventA(0x1F0003, 0, "x64sync.none"));
}

static void timers(void) {
    made("timer a", CreateWaitableTimerA(0, 1, "x64sync.timer"));
    made("timer w", CreateWaitableTimerW(0, 1, u"x64sync.timer"));
    made("timer ex a", CreateWaitableTimerExA(0, "x64sync.timer", 0, 0x1F0003));
    made("timer ex w", CreateWaitableTimerExW(0, u"x64sync.timer", 0, 0x1F0003));
    opened("open a", OpenWaitableTimerA(0x1F0003, 0, "x64sync.timer"));
    opened("open w", OpenWaitableTimerW(0x1F0003, 0, u"x64sync.timer"));
    made("open missing", OpenWaitableTimerA(0x1F0003, 0, "x64sync.none"));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    mutexes();
    semaphores();
    events();
    timers();
    TerminateProcess(GetCurrentProcess(), 42);
    ExitProcess(1);
}
