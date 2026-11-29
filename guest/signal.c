/*
 * 合図の縦断シナリオ (msvcrt.dll の signal・raise、kernel32 の SetConsoleCtrlHandler):
 *
 * - SetConsoleCtrlHandler: 登録、重ねた登録、外すこと、登録していない関数を外すこと、NULL の印、
 *   成功が最後のエラーを変えないこと。
 * - signal は前の関数を返し、知らない合図と SIG_ACK・SIG_SGE は SIG_ERR と EINVAL。raise は関数を
 *   SIG_DFL に戻してから呼び (SIGFPE には二つ目の引数)、SIG_IGN なら何もせず 0、知らない合図は -1。
 * - SIGFPE・SIGILL・SIGSEGV の関数はスレッドごと、SIGINT などはプロセスに一つ。
 *
 * 全て stdout に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static int last_number = -1;
static int last_code = -1;
static int calls;

static void __cdecl handler(int number) {
    last_number = number;
    calls++;
}

static void __cdecl other_handler(int number) {
    last_number = number + 100;
    calls++;
}

static void __cdecl fpe_handler(int number, int code) {
    last_number = number;
    last_code = code;
    calls++;
}

static BOOL WINAPI ctrl_a(DWORD event) {
    (void)event;
    return TRUE;
}

static BOOL WINAPI ctrl_b(DWORD event) {
    (void)event;
    return FALSE;
}

static void console(void) {
    BOOL result;
    SetLastError(1234);
    result = SetConsoleCtrlHandler((LPVOID)ctrl_a, TRUE);
    fprintf(stdout, "ctrl.add=%d error=%u\n", result, (unsigned int)GetLastError());
    fprintf(stdout, "ctrl.add_again=%d\n", SetConsoleCtrlHandler((LPVOID)ctrl_a, TRUE));
    fprintf(stdout, "ctrl.add_b=%d\n", SetConsoleCtrlHandler((LPVOID)ctrl_b, TRUE));
    SetLastError(1234);
    result = SetConsoleCtrlHandler((LPVOID)ctrl_a, FALSE);
    fprintf(stdout, "ctrl.remove=%d error=%u\n", result, (unsigned int)GetLastError());
    fprintf(stdout, "ctrl.remove_again=%d\n", SetConsoleCtrlHandler((LPVOID)ctrl_a, FALSE));
    SetLastError(1234);
    result = SetConsoleCtrlHandler((LPVOID)ctrl_a, FALSE);
    fprintf(stdout, "ctrl.remove_missing=%d error=%u\n", result, (unsigned int)GetLastError());
    fprintf(stdout, "ctrl.remove_b=%d\n", SetConsoleCtrlHandler((LPVOID)ctrl_b, FALSE));
    SetLastError(1234);
    result = SetConsoleCtrlHandler(NULL, TRUE);
    fprintf(stdout, "ctrl.ignore=%d error=%u\n", result, (unsigned int)GetLastError());
    fprintf(stdout, "ctrl.unignore=%d\n", SetConsoleCtrlHandler(NULL, FALSE));
}

static Handler thread_old;
static Handler thread_int;

static DWORD WINAPI other_thread(LPVOID parameter) {
    (void)parameter;
    thread_old = signal(SIGFPE, handler);
    thread_int = signal(SIGINT, SIG_DFL);
    return 0;
}

static void signals(void) {
    Handler old;
    HANDLE thread;
    int result;
    old = signal(SIGINT, handler);
    fprintf(stdout, "signal.int.first=%d\n", (int)(old == SIG_DFL));
    old = signal(SIGINT, other_handler);
    fprintf(stdout, "signal.int.second=%d\n", (int)(old == handler));
    result = raise(SIGINT);
    fprintf(stdout, "raise.int=%d number=%d calls=%d\n", result, last_number, calls);
    old = signal(SIGINT, handler);
    fprintf(stdout, "raise.int.reset=%d\n", (int)(old == SIG_DFL));

    old = signal(SIGFPE, (Handler)(void *)fpe_handler);
    result = raise(SIGFPE);
    fprintf(stdout, "raise.fpe=%d old=%d number=%d code=0x%x\n", result, (int)(old == SIG_DFL), last_number, last_code);
    signal(SIGFPE, handler);
    thread = CreateThread(NULL, 0, other_thread, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    fprintf(stdout, "thread.fpe_default=%d\n", (int)(thread_old == SIG_DFL));
    fprintf(stdout, "thread.int_shared=%d\n", (int)(thread_int == handler));
    old = signal(SIGFPE, SIG_DFL);
    fprintf(stdout, "thread.fpe_kept=%d\n", (int)(old == handler));

    signal(SIGILL, handler);
    signal(SIGSEGV, other_handler);
    result = raise(SIGILL);
    fprintf(stdout, "raise.ill=%d number=%d\n", result, last_number);
    result = raise(SIGSEGV);
    fprintf(stdout, "raise.segv=%d number=%d\n", result, last_number);
    signal(SIGABRT, handler);
    result = raise(SIGABRT);
    fprintf(stdout, "raise.abrt=%d number=%d\n", result, last_number);
    signal(SIGBREAK, other_handler);
    result = raise(SIGBREAK);
    fprintf(stdout, "raise.break=%d number=%d\n", result, last_number);

    calls = 0;
    signal(SIGTERM, SIG_IGN);
    result = raise(SIGTERM);
    old = signal(SIGTERM, SIG_DFL);
    fprintf(stdout, "raise.ignored=%d calls=%d kept=%d\n", result, calls, (int)(old == SIG_IGN));

    *_errno() = 0;
    old = signal(3, handler);
    fprintf(stdout, "signal.unknown=%d errno=%d\n", (int)(old == SIG_ERR), *_errno());
    *_errno() = 0;
    old = signal(SIGINT, (Handler)4);
    fprintf(stdout, "signal.ack=%d errno=%d\n", (int)(old == SIG_ERR), *_errno());
    *_errno() = 0;
    old = signal(SIGINT, (Handler)3);
    fprintf(stdout, "signal.sge=%d errno=%d\n", (int)(old == SIG_ERR), *_errno());
    *_errno() = 0;
    result = raise(3);
    fprintf(stdout, "raise.unknown=%d errno=%d\n", result, *_errno());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "signal: start\n");
    console();
    signals();
    fprintf(stdout, "signal: done\n");
    fflush(stdout);
    ExitProcess(42);
}
