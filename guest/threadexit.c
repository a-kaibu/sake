/*
 * スレッドを終えることの縦断シナリオ (kernel32 の ExitThread、msvcrt.dll の _beginthreadex・_endthreadex):
 *
 * - ExitThread はその場でスレッドを終え、後ろは動かない。終了コードは GetExitCodeThread で読める。
 * - _beginthreadex のスレッドは、開始関数の値か _endthreadex の値で終わる。errno と rand の種は
 *   スレッドごとで、新しいスレッドの種は 1 から始まる。
 * - 最後に、最初のスレッドが ExitThread(42) を呼ぶ。他にスレッドが無いので、プロセスが 42 で終わる。
 */
#include "out.h"
#include "crt.h"

static volatile DWORD after_exit;

static DWORD WINAPI exits_early(LPVOID parameter) {
    (void)parameter;
    ExitThread(5);
    after_exit = 1;
    return 6;
}

static unsigned int WINAPI returns(void *parameter) {
    *_errno() = 33;
    return (unsigned int)parameter + rand();
}

static unsigned int WINAPI ends_early(void *parameter) {
    (void)parameter;
    _endthreadex(9);
    after_exit = 2;
    return 10;
}

static void wait_line(const char *name, HANDLE thread) {
    DWORD code = 0xdeadbeefu;
    line(name, WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    put(name);
    put(".code");
    line("", code);
    CloseHandle(thread);
}

void entry(void) {
    HANDLE thread;
    unsigned int id = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("threadexit: start\r\n");

    thread = CreateThread(NULL, 0, exits_early, NULL, 0, NULL);
    wait_line("exit_thread", thread);
    line("exit_thread.after", after_exit);

    *_errno() = 0;
    thread = _beginthreadex(NULL, 0, returns, (void *)100, 0, &id);
    line("begin.ok", (DWORD)(thread != NULL));
    line("begin.id", (DWORD)(id != 0));
    wait_line("begin", thread);
    line("begin.errno.here", (DWORD)*_errno());
    line("begin.rand.here", (DWORD)rand());

    thread = _beginthreadex(NULL, 0, ends_early, NULL, 0, NULL);
    wait_line("end", thread);
    line("end.after", after_exit);

    put("threadexit: done\r\n");
    ExitThread(42);
}
