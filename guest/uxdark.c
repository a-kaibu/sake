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

void entry(void) {
    static const int MODES[] = {1, 1, 2, 3, 0, 0};
    DWORD i;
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
    put("uxdark: end\r\n");
    ExitProcess(42);
}
