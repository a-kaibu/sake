/*
 * 子の起動を 32 ビットと x64 の両方で確かめる (kernel32 の CreateProcessA・CreateProcessW・WinExec)。同じ実行ファイルを引数付きで子にする。
 *
 * - " child pipe" の子は、STARTF_USESTDHANDLES で渡した出力のパイプへ、引数の後ろの長さと GetStartupInfoA の欄を書く。
 * - " child w" の子は終了コード 7 で終わるだけ。
 * - " child exec" の子は、WinExec の表示の指定を名前に持つイベントを合図する。
 *
 * 親は呼び出しの答えと最後のエラーと、子の終了コードと、パイプから読んだ中身を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define CHILD_EXIT 7u
#define WAIT_LIMIT 10000u
#define SHOW 5u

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
    DWORD length;
    LPVOID descriptor;
    BOOL inherit;
} ATTRIBUTES;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFO *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI CreateProcessW(const WCHAR *application, WCHAR *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, const WCHAR *directory, STARTUPINFO *startup,
                                  PROCESS_INFORMATION *information);
IMPORT unsigned int WINAPI WinExec(LPCSTR command, unsigned int show);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, ATTRIBUTES *attributes, DWORD size);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT LPCSTR WINAPI GetCommandLineA(void);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, WCHAR *name, DWORD size);
IMPORT void WINAPI GetStartupInfoA(STARTUPINFO *info);
IMPORT HANDLE WINAPI OpenEventA(DWORD access, BOOL inherit, LPCSTR name);

#define EVENT_ALL_ACCESS 0x1F0003u
#define EXEC_EVENT "sake.spawn.exec5"

static char self[260];
static char command[400];
static WCHAR wide_self[260];

/* 文字列 `text` の中の `word` の後ろ。無ければ 0。 */
static const char *after(const char *text, const char *word) {
    for (; *text != 0; text++) {
        const char *a = text, *b = word;
        while (*b != 0 && *a == *b) {
            a++;
            b++;
        }
        if (*b == 0)
            return a;
    }
    return 0;
}

static void compose(const char *suffix) {
    unsigned int at = 0, i;
    for (i = 0; self[i] != 0; i++)
        command[at++] = self[i];
    for (i = 0; suffix[i] != 0; i++)
        command[at++] = suffix[i];
    command[at] = 0;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void finished(const char *name, const PROCESS_INFORMATION *info) {
    DWORD code = 0;
    WaitForSingleObject(info->process, WAIT_LIMIT);
    GetExitCodeProcess(info->process, &code);
    line(name, code);
    CloseHandle(info->process);
    CloseHandle(info->thread);
}

static void child(const char *mode) {
    STARTUPINFO info;
    if (after(mode, "pipe") != 0) {
        GetStartupInfoA(&info);
        line("child.flags", info.flags & 0x101u);
        ExitProcess(CHILD_EXIT);
    }
    if (after(mode, "exec") != 0) {
        GetStartupInfoA(&info);
        if ((info.flags & 1u) != 0 && info.show == SHOW)
            SetEvent(OpenEventA(EVENT_ALL_ACCESS, FALSE, EXEC_EVENT));
    }
    ExitProcess(CHILD_EXIT);
}

static void piped(void) {
    ATTRIBUTES attributes = {sizeof(ATTRIBUTES), 0, TRUE};
    STARTUPINFO startup = {0};
    PROCESS_INFORMATION info = {0};
    HANDLE read, write, in_read, in_write;
    char bytes[128];
    DWORD got;
    BOOL made;
    CreatePipe(&read, &write, &attributes, 0);
    CreatePipe(&in_read, &in_write, &attributes, 0);
    startup.cb = sizeof startup;
    startup.flags = 0x100u;
    startup.input = in_read;
    startup.output = write;
    startup.error = write;
    compose(" child pipe");
    SetLastError(MARK);
    made = CreateProcessA(0, command, 0, 0, TRUE, 0, 0, 0, &startup, &info);
    result("piped", (DWORD)made);
    CloseHandle(write);
    while (ReadFile(read, bytes, sizeof bytes - 1, &got, 0) && got != 0) {
        bytes[got] = 0;
        put(bytes);
    }
    finished("piped.code", &info);
}

static void wide(void) {
    STARTUPINFO startup = {0};
    PROCESS_INFORMATION info = {0};
    WCHAR line_text[] = {'x', ' ', 'c', 'h', 'i', 'l', 'd', ' ', 'w', 0};
    BOOL made;
    GetModuleFileNameW(0, wide_self, 260);
    startup.cb = sizeof startup;
    SetLastError(MARK);
    made = CreateProcessW(wide_self, line_text, 0, 0, FALSE, 0, 0, 0, &startup, &info);
    result("wide", (DWORD)made);
    finished("wide.code", &info);
}

static void exec(void) {
    HANDLE done = CreateEventA(0, FALSE, FALSE, EXEC_EVENT);
    compose(" child exec");
    SetLastError(MARK);
    result("exec", (DWORD)WinExec(command, SHOW));
    line("exec.shown", WaitForSingleObject(done, WAIT_LIMIT));
}

static void missing(void) {
    STARTUPINFO startup = {0};
    PROCESS_INFORMATION info = {0};
    char name[] = "C:\\sake-no-such-file.exe";
    startup.cb = sizeof startup;
    SetLastError(MARK);
    result("missing", (DWORD)CreateProcessA(0, name, 0, 0, FALSE, 0, 0, 0, &startup, &info));
    line("missing.process", info.process != 0);
    SetLastError(MARK);
    result("missing.exec", (DWORD)WinExec(name, SHOW));
}

void entry(void) {
    const char *mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    mode = after(GetCommandLineA(), " child");
    if (mode != 0)
        child(mode);
    GetModuleFileNameA(0, self, sizeof self);
    put("spawn: start\r\n");
    piped();
    wide();
    exec();
    missing();
    put("spawn: end\r\n");
    ExitProcess(42);
}
