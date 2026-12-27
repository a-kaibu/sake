/*
 * プロセスとスレッドの CPU の割り当ての縦断シナリオ (kernel32 の OpenProcess・GetProcessAffinityMask・
 * SetThreadAffinityMask・CloseHandle と GetTickCount)。吉里吉里2 は起動の初めに自分のプロセスを
 * PROCESS_QUERY_INFORMATION で開いて割り当てを問い、止めて作ったスレッドを CPU 1 に固めてから動かす。
 *
 * - OpenProcess: 自分の ID・0・無い ID・継承の指定の答えと最後のエラー。
 * - GetProcessAffinityMask: 開いたハンドル・疑似ハンドル・スレッドのハンドル・閉じたハンドルの答え、二つのマスクと最後のエラー。
 * - CloseHandle: プロセスのハンドルを二度閉じる。
 * - SetThreadAffinityMask: 止めたスレッド・疑似ハンドルに、プロセスの中のマスク・0・外のマスクを与えたときの前のマスクとエラー。
 * - GetTickCount: 最後のエラーを変えないこと、Sleep の後に進むこと。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *process_mask, DWORD *system_mask);
IMPORT DWORD WINAPI SetThreadAffinityMask(HANDLE thread, DWORD mask);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);
IMPORT DWORD WINAPI ResumeThread(HANDLE thread);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);

#define MARK 1234u
#define PROCESS_QUERY_INFORMATION 0x400u
#define CREATE_SUSPENDED 0x4u
#define INFINITE 0xFFFFFFFFu

static DWORD WINAPI worker(LPVOID parameter) {
    (void)parameter;
    return 9;
}

static void answer(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void ask(const char *name, HANDLE process) {
    DWORD process_mask = 0xAAAAAAAAu;
    DWORD system_mask = 0x55555555u;
    BOOL ok;
    SetLastError(MARK);
    ok = GetProcessAffinityMask(process, &process_mask, &system_mask);
    put(name);
    put("=");
    put_hex(ok);
    put(" error=");
    put_hex(GetLastError());
    put(" process=");
    put_hex(process_mask);
    put(" system=");
    put_hex(system_mask);
    put("\r\n");
}

static void open_as(const char *name, DWORD access, BOOL inherit, DWORD id) {
    HANDLE process;
    SetLastError(MARK);
    process = OpenProcess(access, inherit, id);
    put(name);
    put("=");
    put_hex(process != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (process != NULL) {
        CloseHandle(process);
    }
}

static void pin(const char *name, HANDLE thread, DWORD mask) {
    DWORD previous;
    SetLastError(MARK);
    previous = SetThreadAffinityMask(thread, mask);
    answer(name, previous);
}

void entry(void) {
    HANDLE self;
    HANDLE thread;
    DWORD first;
    DWORD later;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("affinity: start\r\n");

    SetLastError(MARK);
    self = OpenProcess(PROCESS_QUERY_INFORMATION, FALSE, GetCurrentProcessId());
    line("open.self", self != NULL);
    line("open.self.error", GetLastError());
    open_as("open.zero", PROCESS_QUERY_INFORMATION, FALSE, 0);
    open_as("open.missing", PROCESS_QUERY_INFORMATION, FALSE, 0xFFFFFFF0u);
    open_as("open.inherit", PROCESS_QUERY_INFORMATION, TRUE, GetCurrentProcessId());
    open_as("open.all", 0x1F0FFFu, FALSE, GetCurrentProcessId());

    ask("ask.opened", self);
    ask("ask.pseudo", GetCurrentProcess());
    ask("ask.thread", GetCurrentThread());
    ask("ask.invalid", (HANDLE)0x1234);

    SetLastError(MARK);
    answer("close.first", CloseHandle(self));
    SetLastError(MARK);
    answer("close.again", CloseHandle(self));
    ask("ask.closed", self);

    thread = CreateThread(NULL, 0, worker, NULL, CREATE_SUSPENDED, NULL);
    pin("pin.first", thread, 1);
    pin("pin.again", thread, 1);
    pin("pin.zero", thread, 0);
    pin("pin.outside", thread, 0x80000000u);
    pin("pin.after_refused", thread, 1);
    /* 在る CPU と無い CPU の両方のビット。 */
    pin("pin.mixed", thread, 0x80000002u);
    pin("pin.mixed.now", thread, 1);
    pin("pin.pseudo", GetCurrentThread(), 1);
    pin("pin.pseudo.again", GetCurrentThread(), 1);
    pin("pin.invalid", (HANDLE)0x1234, 1);
    ResumeThread(thread);
    line("worker.wait", WaitForSingleObject(thread, INFINITE));

    SetLastError(MARK);
    first = GetTickCount();
    line("tick.error", GetLastError());
    Sleep(100);
    later = GetTickCount();
    line("tick.moves", later - first >= 90 && later - first < 1000);
    put("affinity: exit\r\n");
    ExitProcess(42);
}
