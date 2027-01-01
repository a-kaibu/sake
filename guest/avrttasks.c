#include "out.h"
#include "win.h"
/*
 * 時間を守る仕事のうち、"Pro Audio" と "Audio" の他の、Windows に登録のある名前: 入れる、優先度、入ったまま置く優先度、抜ける。
 *
 * - <名前>: 新しい組に入って抜ける。小文字の名前も一つ。
 * - second*: "Games" に入ったスレッドが、その組の番号で "Capture" に、新しい組の "Capture" に、登録の無い名前に、渡されていない番号で入る。
 * - emptied: 全て抜けた組の番号で同じ仕事に入る。
 *
 * "Pro Audio" と "Audio" の優先度は guest/avrtset.c が測る (同じ実機でもプロセスごとに 15 と 18、13 と 15 を答えた)。
 */

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT int WINAPI GetThreadPriority(HANDLE thread);
IMPORT BOOL WINAPI SetThreadPriority(HANDLE thread, int priority);

typedef HANDLE (WINAPI *SET)(const char *task, DWORD *index);
typedef BOOL (WINAPI *REVERT)(HANDLE handle);

static SET set;
static REVERT revert;

static void rank(const char *name) {
    line(name, (DWORD)GetThreadPriority(GetCurrentThread()));
}

static HANDLE take(const char *name, const char *task, DWORD *index) {
    HANDLE made;
    DWORD before = *index, error;
    SetLastError(1234u);
    made = set(task, index);
    error = GetLastError();
    put(name);
    line(" made", made != NULL);
    line("  error", error);
    line("  index", *index == before ? 0 : 1);
    line("  numbered", *index != 0);
    rank("  priority");
    return made;
}

static void did(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    line(" ok", (DWORD)ok);
    line("  error", error);
    rank("  priority");
}

static void one(const char *task) {
    DWORD index = 0;
    HANDLE made = take(task, task, &index);
    SetLastError(1234u);
    did("  revert", revert(made));
}

void entry(void) {
    static const char *const names[] = {"Games", "Capture", "Distribution", "Playback", "Window Manager", "DisplayPostProcessing", "games"};
    HANDLE module, made, other;
    DWORD index = 0, games, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("avrttasks: start\r\n");
    module = LoadLibraryA("avrt.dll");
    set = (SET)GetProcAddress(module, "AvSetMmThreadCharacteristicsA");
    revert = (REVERT)GetProcAddress(module, "AvRevertMmThreadCharacteristics");
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        one(names[i]);
    }
    made = take("held", "Games", &index);
    games = index;
    take("second", "Capture", &index);
    line("  same", index == games);
    index = 0;
    take("second.fresh", "Capture", &index);
    index = 0;
    take("second.unknown", "No Such Task", &index);
    index = 0x7FFFFFFFu;
    take("second.stranger", "Games", &index);
    SetLastError(1234u);
    did("held.revert", revert(made));
    index = games;
    other = take("emptied", "Games", &index);
    line("  same", index == games);
    SetLastError(1234u);
    did("emptied.revert", revert(other));
    index = 0;
    made = take("inside", "Games", &index);
    SetLastError(1234u);
    did("inside.highest", SetThreadPriority(GetCurrentThread(), 2));
    SetLastError(1234u);
    did("inside.revert", revert(made));
    put("avrttasks: end\r\n");
    ExitProcess(42);
}
