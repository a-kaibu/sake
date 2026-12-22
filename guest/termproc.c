/*
 * プロセスを終わらせるゲスト (kernel32 の TerminateProcess)。同じ実行ファイルを引数 "child <一文字>" で子として起こす。
 *
 * - child.*: 待っている子を終わらせた答えと、子の終了コード。終わった子をもう一度終わらせた答え。
 * - child.affinity 〜 child.kept・child.ended.*: 子のプロセスの CPU の割り当て (動く間と終わった後)。
 * - right.*: 終わらせる権利の無いハンドルと有るハンドル。
 * - self.*・leave.*: 自分を TerminateProcess で終える子と ExitProcess で終える子が、TLS の関数に DLL_PROCESS_DETACH を知らせるか。
 *
 * 子は出力を書かない (標準出力を受け継がない)。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

typedef void(WINAPI *TLS_CALLBACK)(LPVOID base, DWORD reason, LPVOID reserved);
typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *mask, DWORD *system);
IMPORT BOOL WINAPI SetProcessAffinityMask(HANDLE process, DWORD mask);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);

#define MARK 1234u
#define EVENT_ALL_ACCESS 0x1F0003u
#define READY "sake.termproc.ready"
#define DETACH "sake.termproc.detach"
#define PROCESS_TERMINATE 1u
#define PROCESS_QUERY_INFORMATION 0x400u

static void raise_named(const char *name) {
    HANDLE event = OpenEventA(EVENT_ALL_ACCESS, FALSE, name);
    if (event != NULL) {
        SetEvent(event);
        CloseHandle(event);
    }
}

static void WINAPI callback(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    (void)reserved;
    if (reason == 0) {
        raise_named(DETACH);
    }
}

DWORD _tls_index = 0;
__attribute__((section(".tls"))) DWORD _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) DWORD _tls_end = 0;
__attribute__((section(".CRT$XLA"))) TLS_CALLBACK __xl_a = 0;
__attribute__((section(".CRT$XLB"))) TLS_CALLBACK tls_callback = callback;
__attribute__((section(".CRT$XLZ"))) TLS_CALLBACK __xl_z = 0;
extern const TLS_DIRECTORY _tls_used;
const TLS_DIRECTORY _tls_used = {
    (DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, (DWORD)(&__xl_a + 1), 0, 0,
};

static HANDLE detached;

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* コマンド行の " child " の後ろの一文字。無ければ 0。 */
static char mode_of(const char *line) {
    DWORD i;
    for (i = 0; line[i] != 0; i++) {
        if (line[i] == ' ' && line[i + 1] == 'c' && line[i + 2] == 'h' && line[i + 3] == 'i' && line[i + 4] == 'l' &&
            line[i + 5] == 'd' && line[i + 6] == ' ') {
            return line[i + 7];
        }
    }
    return 0;
}

static void child(char mode) {
    raise_named(READY);
    if (mode == 'w') {
        WaitForSingleObject(CreateEventA(NULL, TRUE, FALSE, NULL), 60000);
    }
    if (mode == 's') {
        TerminateProcess(GetCurrentProcess(), 5);
    }
    ExitProcess(6);
}

static PROCESS_INFORMATION begin(char mode) {
    static char command[400];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    const char *words = "\" child ";
    DWORD at;
    DWORD i;
    command[0] = '"';
    at = 1 + GetModuleFileNameA(NULL, command + 1, 300);
    for (i = 0; words[i] != 0; i++) {
        command[at++] = words[i];
    }
    command[at++] = mode;
    command[at] = 0;
    startup.cb = sizeof startup;
    CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info);
    SetLastError(MARK);
    return info;
}

static void ending(const char *name, const char *detach, char mode) {
    PROCESS_INFORMATION info = begin(mode);
    DWORD code = 0;
    WaitForSingleObject(info.process, 10000);
    GetExitCodeProcess(info.process, &code);
    line(name, code);
    line(detach, WaitForSingleObject(detached, 0));
    CloseHandle(info.process);
    CloseHandle(info.thread);
}

static void affinity(const char *name, HANDLE process) {
    DWORD mask = 0x77u;
    DWORD system = 0x77u;
    SetLastError(MARK);
    result(name, (DWORD)GetProcessAffinityMask(process, &mask, &system));
    line(" mask", mask);
    line(" system", system);
    SetLastError(MARK);
}

void entry(void) {
    PROCESS_INFORMATION info;
    HANDLE ready;
    HANDLE own;
    DWORD code = 0;
    char mode = mode_of(GetCommandLineA());
    if (mode != 0) {
        child(mode);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ready = CreateEventA(NULL, FALSE, FALSE, READY);
    detached = CreateEventA(NULL, FALSE, FALSE, DETACH);

    info = begin('w');
    WaitForSingleObject(ready, 10000);
    affinity("child.affinity", info.process);
    result("child.confine", (DWORD)SetProcessAffinityMask(info.process, 3));
    affinity("child.confined", info.process);
    result("child.confine.outside", (DWORD)SetProcessAffinityMask(info.process, 0x80000000u));
    affinity("child.kept", info.process);
    SetLastError(MARK);
    result("child.thread", (DWORD)TerminateProcess(info.thread, 9));
    result("child", (DWORD)TerminateProcess(info.process, 9));
    result("child.wait", WaitForSingleObject(info.process, 10000));
    GetExitCodeProcess(info.process, &code);
    line("child.code", code);
    GetExitCodeThread(info.thread, &code);
    line("child.thread.code", code);
    line("child.detach", WaitForSingleObject(detached, 0));
    SetLastError(MARK);
    result("child.again", (DWORD)TerminateProcess(info.process, 10));
    GetExitCodeProcess(info.process, &code);
    line("child.again.code", code);
    affinity("child.ended.affinity", info.process);
    result("child.ended.confine", (DWORD)SetProcessAffinityMask(info.process, 1));
    result("child.ended.confine.outside", (DWORD)SetProcessAffinityMask(info.process, 0x80000000u));
    result("child.ended.confine.zero", (DWORD)SetProcessAffinityMask(info.process, 0));
    affinity("child.ended.kept", info.process);
    CloseHandle(info.process);
    CloseHandle(info.thread);

    ending("self", "self.detach", 's');
    ending("leave", "leave.detach", 'x');

    own = OpenProcess(PROCESS_QUERY_INFORMATION, FALSE, GetCurrentProcessId());
    SetLastError(MARK);
    result("right.query", (DWORD)TerminateProcess(own, 1));
    CloseHandle(own);
    own = OpenProcess(PROCESS_TERMINATE, FALSE, GetCurrentProcessId());
    put("termproc: end\r\n");
    TerminateProcess(own, 42);
    put("termproc: returned\r\n");
    ExitProcess(1);
}
