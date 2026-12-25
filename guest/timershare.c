/*
 * プロセスをまたぐ名前つきの待機可能タイマと mutex の縦断シナリオ (kernel32 の CreateWaitableTimerA・OpenWaitableTimerA・
 * SetWaitableTimer・CreateMutexA・OpenMutexA・CreateProcessA)。
 *
 * 子が作って動かしたタイマと、持ったままの mutex を親が開き、子が終わった後も動き続けるかを見る。
 *
 * - once: 子が作り、子の終わった後に期限の来る一度だけのタイマ。
 * - cycle: 子が作った周期のタイマ。子の終わりの後も繰り返すか。
 * - ours: 親が作り、子が動かしたタイマ。
 * - held: 子が持ったまま終わった mutex。
 * - gone: 子だけが開いていた名前は、子の終わりで消えるか。
 *
 * 時刻は測らず、待ちの答えと最後のエラーだけを書く。
 */
#include "out.h"
#include "win.h"

IMPORT HANDLE WINAPI CreateWaitableTimerA(LPVOID security, BOOL manual, LPCSTR name);
IMPORT HANDLE WINAPI OpenWaitableTimerA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT BOOL WINAPI SetWaitableTimer(HANDLE timer, const LONGLONG *due, LONG period, LPVOID routine, LPVOID argument, BOOL resume);
IMPORT BOOL WINAPI CancelWaitableTimer(HANDLE timer);
IMPORT BOOL WINAPI ReleaseMutex(HANDLE mutex);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI CreateMutexA(LPVOID security, BOOL owned, LPCSTR name);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, BOOL inherit, LPCSTR name);

typedef struct {
    DWORD cb;
    DWORD words[16];
} STARTUP;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security, BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUP *startup, PROCESS *info);

#define MARK 1234u
#define TIMER_ALL 0x1F0003u
#define MUTEX_ALL 0x1F0001u
#define MILLIS 10000LL

static void row(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void child(void) {
    HANDLE ready = OpenEventA(0x1F0003, FALSE, "SakeShareReady");
    HANDLE go = OpenEventA(0x1F0003, FALSE, "SakeShareGo");
    HANDLE once = CreateWaitableTimerA(NULL, TRUE, "SakeShareOnce");
    HANDLE cycle = CreateWaitableTimerA(NULL, FALSE, "SakeShareCycle");
    HANDLE ours = OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareOurs");
    LONGLONG due = -600 * MILLIS;
    CreateWaitableTimerA(NULL, FALSE, "SakeShareGone");
    CreateMutexA(NULL, TRUE, "SakeShareHeld");
    SetWaitableTimer(cycle, &due, 40, NULL, NULL, FALSE);
    SetWaitableTimer(ours, &due, 0, NULL, NULL, FALSE);
    SetEvent(ready);
    WaitForSingleObject(go, 10000);
    due = -300 * MILLIS;
    SetWaitableTimer(once, &due, 0, NULL, NULL, FALSE);
    ExitProcess(7);
}

static int is_child(const char *line) {
    DWORD n = length(line);
    return n > 6 && line[n - 6] == ' ' && line[n - 5] == 'c' && line[n - 4] == 'h' && line[n - 3] == 'i' && line[n - 2] == 'l' && line[n - 1] == 'd';
}

void entry(void) {
    static char command[600];
    static const char TAIL[] = "\" child";
    STARTUP startup = {0};
    PROCESS info = {0};
    HANDLE ready;
    HANDLE go;
    HANDLE ours;
    HANDLE once;
    HANDLE cycle;
    HANDLE held;
    DWORD at;
    DWORD i;
    if (is_child(GetCommandLineA())) {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("timershare: start\r\n");
    ready = CreateEventA(NULL, FALSE, FALSE, "SakeShareReady");
    go = CreateEventA(NULL, FALSE, FALSE, "SakeShareGo");
    ours = CreateWaitableTimerA(NULL, TRUE, "SakeShareOurs");
    command[0] = '"';
    at = 1 + GetModuleFileNameA(NULL, command + 1, 560);
    for (i = 0; i < sizeof TAIL; i++) {
        command[at + i] = TAIL[i];
    }
    startup.cb = sizeof startup;
    SetLastError(MARK);
    row("create", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    row("ready", WaitForSingleObject(ready, 10000));
    once = OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareOnce");
    row("once open", once != NULL);
    cycle = OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareCycle");
    row("cycle open", cycle != NULL);
    held = OpenMutexA(MUTEX_ALL, FALSE, "SakeShareHeld");
    row("held open", held != NULL);
    row("held wait", WaitForSingleObject(held, 0));
    SetEvent(go);
    row("ended", WaitForSingleObject(info.process, 10000));
    row("held abandoned", WaitForSingleObject(held, 5000));
    row("held release", (DWORD)ReleaseMutex(held));
    row("once wait", WaitForSingleObject(once, 5000));
    row("once stays", WaitForSingleObject(once, 0));
    row("cycle wait", WaitForSingleObject(cycle, 5000));
    row("cycle next", WaitForSingleObject(cycle, 5000));
    row("cycle third", WaitForSingleObject(cycle, 5000));
    row("cycle cancel", (DWORD)CancelWaitableTimer(cycle));
    WaitForSingleObject(cycle, 0);
    SetLastError(MARK);
    row("cycle stopped", WaitForSingleObject(cycle, 200));
    row("ours wait", WaitForSingleObject(ours, 5000));
    row("gone", OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareGone") != NULL);
    row("once close", (DWORD)CloseHandle(once));
    row("once closed", OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareOnce") != NULL);
    row("cycle close", (DWORD)CloseHandle(cycle));
    row("cycle closed", OpenWaitableTimerA(TIMER_ALL, FALSE, "SakeShareCycle") != NULL);
    put("timershare: end\r\n");
    ExitProcess(42);
}
