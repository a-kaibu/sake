/*
 * uxtheme の、名前の無いダークモードの関数 (序数 104・106・132・135・136)。Notepad++ が起動のときに呼ぶ。返り値 (bool は下の 1 バイト) と
 * 最後のエラーを、アプリの暗い色の指定を変える前と後で出す。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef int (WINAPI *ModeFn)(int);
typedef unsigned char (WINAPI *AskFn)(void);
typedef void (WINAPI *DoFn)(void);
typedef BOOL (WINAPI *AskThemedFn)(void);

#define MARK 1234u

static HANDLE uxtheme;

static void *ordinal(DWORD number) {
    return GetProcAddress(uxtheme, (LPCSTR)(DWORD)number);
}

static void tail(void) {
    line(" error", GetLastError());
    SetLastError(MARK);
}

static void ask(const char *name, DWORD number) {
    AskFn fn = (AskFn)ordinal(number);
    unsigned char answer = fn();
    put(name);
    put("\r\n");
    line(" answer", answer);
    tail();
}

static void contrast(int mode) {
    ModeFn fn = (ModeFn)ordinal(106);
    int answer = fn(mode);
    line("contrast.mode", (DWORD)mode);
    line(" answer", (DWORD)answer & 0xffu);
    tail();
}

static void preferred(int mode) {
    ModeFn fn = (ModeFn)ordinal(135);
    int previous = fn(mode);
    line("preferred.mode", (DWORD)mode);
    line(" previous", (DWORD)previous);
    tail();
}

static void act(const char *name, DWORD number) {
    DoFn fn = (DoFn)ordinal(number);
    fn();
    put(name);
    put("\r\n");
    tail();
}

static void state(void) {
    ask("apps.dark", 132);
    contrast(0);
    contrast(1);
}

typedef struct {
    DWORD size;
    DWORD unused[16];
} STARTUPINFOA;

typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;

IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

/* 子が一つだけ呼ぶ関数。'0' は何も呼ばない。 */
static void child(char which) {
    uxtheme = LoadLibraryA("uxtheme.dll");
    if (which == '1') {
        ((DoFn)ordinal(104))();
    } else if (which == '2') {
        ((ModeFn)ordinal(106))(0);
    } else if (which == '3') {
        ((AskFn)ordinal(132))();
    } else if (which == '4') {
        ((ModeFn)ordinal(135))(1);
    } else if (which == '5') {
        ((DoFn)ordinal(136))();
    }
    ExitProcess((DWORD)((AskThemedFn)GetProcAddress(uxtheme, "IsAppThemed"))());
}

/* 自分をもう一つ起こして `which` を呼ばせ、その後の最初の IsAppThemed を返す。 */
static DWORD after(char which) {
    static char command[0x400];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION made;
    DWORD code = 0;
    DWORD length;
    command[0] = '"';
    length = 1 + GetModuleFileNameA(NULL, command + 1, sizeof command - 16);
    command[length++] = '"';
    command[length++] = ' ';
    command[length++] = '#';
    command[length++] = which;
    command[length] = 0;
    startup.size = sizeof startup;
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &made)) {
        return GetLastError();
    }
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, &code);
    CloseHandle(made.thread);
    CloseHandle(made.process);
    return code;
}

void entry(void) {
    static const int MODES[] = {1, 1, 2, 3, 0, 0};
    DWORD i;
    const char *at;
    for (at = GetCommandLineA(); *at; at++) {
        if (at[0] == ' ' && at[1] == '#') {
            child(at[2]);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uxdark: start\r\n");
    uxtheme = LoadLibraryA("uxtheme.dll");
    line("found.104", ordinal(104) != NULL);
    line("found.106", ordinal(106) != NULL);
    line("found.132", ordinal(132) != NULL);
    line("found.135", ordinal(135) != NULL);
    line("found.136", ordinal(136) != NULL);
    SetLastError(MARK);
    /* 一度も refresh しないうちの指定。 */
    preferred(2);
    state();
    preferred(0);
    state();
    act("refresh", 104);
    act("flush", 136);
    for (i = 0; i < sizeof MODES / sizeof MODES[0]; i++) {
        preferred(MODES[i]);
        act("refresh", 104);
        act("flush", 136);
        state();
    }
    /* 上の関数の後の、プロセスで最初と二度目の IsAppThemed。 */
    AskThemedFn themed = (AskThemedFn)GetProcAddress(uxtheme, "IsAppThemed");
    for (i = 0; i < 2; i++) {
        line("themed", (DWORD)themed());
        tail();
    }
    /* 一つの関数だけを呼んだプロセスの、最初の IsAppThemed。 */
    for (i = 0; i < 6; i++) {
        line("after", i);
        line(" themed", after((char)('0' + i)));
    }
    put("uxdark: end\r\n");
    ExitProcess(42);
}
