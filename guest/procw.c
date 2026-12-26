/*
 * kernel32 の CreateProcessW と WinExec。同じ実行ファイルを引数 "child" の後に文字を足して子として起こす。
 *
 * 子かどうかは名前付きの対応表がもうあるかで決める (アプリケーションの名前だけで起こした子のコマンド行には "child" が無く、
 * コマンド行で決めると親をもう一度走らせて子が際限なく増える)。子は、名前付きの対応表へ、コマンド行の "child" より後ろの UTF-16 の単位 (8 個まで) と、GetStartupInfoA の dwFlags と
 * wShowWindow を書き、終了コード 7 で終わる。親はそれを書き出す。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define FILE_MAP_ALL_ACCESS 0xF001Fu
#define REPORT "sake.procw.report"
#define DONE "sake.procw.done"
#define CHILD_EXIT 7u
#define WAIT_LIMIT 10000u
#define ARGUMENTS 8u
#define ALREADY_EXISTS 183u

typedef unsigned short WCHAR;

typedef struct {
    DWORD cb;
    LPVOID reserved;
    LPVOID desktop;
    LPVOID title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFO;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

typedef struct {
    DWORD ran;
    DWORD units;
    DWORD unit[ARGUMENTS];
    DWORD flags;
    DWORD show;
} REPORTED;

IMPORT BOOL WINAPI CreateProcessW(const WCHAR *application, WCHAR *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, const WCHAR *directory, STARTUPINFO *startup,
                                  PROCESS_INFORMATION *information);
IMPORT unsigned int WINAPI WinExec(LPCSTR command, unsigned int show);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT const WCHAR *WINAPI GetCommandLineW(void);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR *name, DWORD size);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT void WINAPI GetStartupInfoA(STARTUPINFO *info);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT LPVOID WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, DWORD size);

static REPORTED *report;
static HANDLE done;

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

/* 対応表を開き、もう親が作ってあったかを返す。 */
static BOOL open_report(void) {
    HANDLE mapping = CreateFileMappingA((HANDLE)-1, 0, PAGE_READWRITE, 0, sizeof(REPORTED), REPORT);
    BOOL existed = GetLastError() == ALREADY_EXISTS;
    report = (REPORTED *)MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, sizeof(REPORTED));
    done = CreateEventA(0, FALSE, FALSE, DONE);
    return existed;
}

/* コマンド行の "child" より後ろの単位の先頭。無ければ 0。 */
static const WCHAR *child_argument(const WCHAR *line) {
    DWORD i;
    for (i = 0; line[i] != 0; i++) {
        if (line[i] == ' ' && line[i + 1] == 'c' && line[i + 2] == 'h' && line[i + 3] == 'i' && line[i + 4] == 'l' &&
            line[i + 5] == 'd')
            return line + i + 6;
    }
    return 0;
}

static void child(const WCHAR *argument) {
    STARTUPINFO info;
    DWORD i;
    GetStartupInfoA(&info);
    for (i = 0; argument != 0 && i < ARGUMENTS && argument[i] != 0; i++)
        report->unit[i] = argument[i];
    report->units = i;
    report->flags = info.flags;
    report->show = (info.flags & 1u) != 0 ? info.show : 0;
    report->ran = 1;
    SetEvent(done);
    ExitProcess(CHILD_EXIT);
}

static void reported(void) {
    DWORD i;
    line("  ran", report->ran);
    line("  units", report->units);
    for (i = 0; i < report->units; i++)
        line("  unit", report->unit[i]);
    line("  flags", report->flags);
    line("  show", report->show);
    report->ran = 0;
    report->units = 0;
    report->flags = 0;
    report->show = 0;
}

static void created(const char *name, const WCHAR *application, WCHAR *command) {
    STARTUPINFO startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD code = 0;
    BOOL made;
    startup.cb = sizeof startup;
    SetLastError(MARK);
    made = CreateProcessW(application, command, 0, 0, FALSE, 0, 0, 0, &startup, &info);
    result(name, (DWORD)made);
    line("  information", info.process != 0 && info.thread != 0 && info.process_id != 0 && info.thread_id != 0);
    if (!made)
        return;
    line("  wait", WaitForSingleObject(info.process, WAIT_LIMIT));
    GetExitCodeProcess(info.process, &code);
    line("  exit", code);
    WaitForSingleObject(done, WAIT_LIMIT);
    reported();
    CloseHandle(info.thread);
    CloseHandle(info.process);
}

static void run(const char *name, const char *command, unsigned int show) {
    DWORD answer;
    SetLastError(MARK);
    answer = WinExec(command, show);
    result(name, answer);
    if (answer <= 31u)
        return;
    line("  wait", WaitForSingleObject(done, WAIT_LIMIT));
    reported();
}

static WCHAR self[260];
static WCHAR command[400];
static char self_ansi[260];
static char command_ansi[400];

static void wide_command(const WCHAR *tail) {
    DWORD at = 0;
    DWORD i;
    command[at++] = '"';
    for (i = 0; self[i] != 0; i++)
        command[at++] = self[i];
    command[at++] = '"';
    for (i = 0; " child"[i] != 0; i++)
        command[at++] = (WCHAR) " child"[i];
    for (i = 0; tail[i] != 0; i++)
        command[at++] = tail[i];
    command[at] = 0;
}

static void ansi_command(const char *tail) {
    DWORD at = 0;
    DWORD i;
    command_ansi[at++] = '"';
    for (i = 0; self_ansi[i] != 0; i++)
        command_ansi[at++] = self_ansi[i];
    command_ansi[at++] = '"';
    for (i = 0; " child"[i] != 0; i++)
        command_ansi[at++] = " child"[i];
    for (i = 0; tail[i] != 0; i++)
        command_ansi[at++] = tail[i];
    command_ansi[at] = 0;
}

__declspec(noreturn) void entry(void) {
    static const WCHAR plain[] = {' ', 'a', 'b', 0};
    static const WCHAR beyond[] = {' ', 0x00E9, 0x65E5, 0xD83D, 0xDE00, 0};
    static const WCHAR absent[] = {'s', 'a', 'k', 'e', '-', 'a', 'b', 's', 'e', 'n', 't', 0};
    static WCHAR missing[] = {'s', 'a', 'k', 'e', '-', 'a', 'b', 's', 'e', 'n', 't', 0};
    if (open_report())
        child(child_argument(GetCommandLineW()));
    out = GetStdHandle((DWORD)-11);
    put("procw: start\r\n");
    GetModuleFileNameW(0, self, 260);
    GetModuleFileNameA(0, self_ansi, sizeof self_ansi);

    wide_command(plain);
    created("command", 0, command);
    wide_command(beyond);
    created("beyond ansi", 0, command);
    wide_command(plain);
    created("application and command", self, command);
    created("application only", self, 0);
    created("missing", 0, missing);
    created("missing application", absent, command);

    ansi_command(" ab");
    run("exec normal", command_ansi, 1);
    run("exec hidden", command_ansi, 0);
    run("exec maximized", command_ansi, 3);
    run("exec missing", "sake-absent", 1);
    ExitProcess(42);
}
