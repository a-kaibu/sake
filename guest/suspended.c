/*
 * 止めて作るスレッドの縦断シナリオ (kernel32 の CreateThread の CREATE_SUSPENDED と ResumeThread)。吉里吉里2 (Delphi の
 * TThread) はスレッドを止めて作り、ResumeThread で動かす。
 *
 * - CREATE_SUSPENDED で作ったスレッドは、待っても動かない (数は 0 のまま)。終了コードは STILL_ACTIVE、待機は時間切れ。
 * - ResumeThread は前の停止の数を返し、スレッドが動き出す。動いているスレッド・終わったスレッド・自分 (疑似ハンドル)・
 *   スレッドでないハンドル・無いハンドルの ResumeThread の答えと最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI GetCurrentThread(void);

#define MARK 1234u
#define CREATE_SUSPENDED 0x4u
#define INFINITE 0xFFFFFFFFu

static volatile DWORD counter;
static HANDLE gate;

static DWORD WINAPI worker(LPVOID parameter) {
    counter += (DWORD)parameter;
    return 77;
}

static DWORD WINAPI waiter(LPVOID parameter) {
    (void)parameter;
    WaitForSingleObject(gate, INFINITE);
    return 5;
}

static void resume(const char *name, HANDLE thread) {
    DWORD answer;
    SetLastError(MARK);
    answer = ResumeThread(thread);
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE thread;
    HANDLE running;
    DWORD id = 0;
    DWORD code = 0;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("suspended: start\r\n");
    gate = CreateEventA(NULL, TRUE, FALSE, NULL);

    SetLastError(MARK);
    thread = CreateThread(NULL, 0, worker, (LPVOID)3, CREATE_SUSPENDED, &id);
    line("create.ok", thread != NULL);
    line("create.id", id != 0);
    line("create.error", GetLastError());
    Sleep(50);
    line("before.counter", counter);
    GetExitCodeThread(thread, &code);
    line("before.code", code);
    line("before.wait", WaitForSingleObject(thread, 0));
    resume("resume", thread);
    line("after.wait", WaitForSingleObject(thread, INFINITE));
    line("after.counter", counter);
    GetExitCodeThread(thread, &code);
    line("after.code", code);
    resume("resume.exited", thread);

    running = CreateThread(NULL, 0, waiter, NULL, 0, NULL);
    Sleep(20);
    resume("resume.running", running);
    SetEvent(gate);
    line("running.wait", WaitForSingleObject(running, INFINITE));

    resume("resume.self", GetCurrentThread());
    resume("resume.event", gate);
    resume("resume.invalid", (HANDLE)0x1234);
    put("suspended: exit\r\n");
    ExitProcess(42);
}
