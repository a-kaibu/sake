#include "out.h"
#include "win.h"
/*
 * 時間を守る仕事のスレッド (体験版 35b2 の音の部品 FMOD): avrt.dll を読み込み、AvSetMmThreadCharacteristicsA でスレッドを仕事の組に
 * 入れ、AvRevertMmThreadCharacteristics で外す。組の番号とハンドルの値は書かない (実行のたびに変わる)。
 *
 * - modules.*: 一つ前の行の後に増えたモジュール。
 * - first・twice: 呼んだスレッドを "Pro Audio" に入れる、もう一度入れる。thread.*: 別のスレッドを同じ組と新しい組に入れる。
 *   ended: 入ったまま終わったスレッドの優先度。
 * - lower・audio・unknown・empty・stranger: 小文字の名前、"Audio"、登録の無い名前、空の名前、渡されていない組の番号。
 * - ranked: SetThreadPriority で置いた優先度から入って抜ける。inside: 入っている間に SetThreadPriority で置く。
 */

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT int WINAPI GetThreadPriority(HANDLE thread);
IMPORT BOOL WINAPI SetThreadPriority(HANDLE thread, int priority);
IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD bytes, DWORD *needed);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);

typedef HANDLE (WINAPI *SET)(const char *task, DWORD *index);
typedef BOOL (WINAPI *REVERT)(HANDLE handle);

static SET set;
static REVERT revert;
static DWORD group;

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

/* 前に呼んだ後に増えたモジュールの名前。知らない名前のものがあれば数を書く。 */
static void modules(const char *name) {
    static const char *const names[] = {"avrt.dll", "sechost.dll"};
    static BOOL seen[2];
    static DWORD before;
    static HANDLE now[256];
    DWORD bytes = 0, i, grown;
    EnumProcessModules((HANDLE)-1, now, sizeof(now), &bytes);
    grown = bytes / 4u - before;
    before = bytes / 4u;
    if (name == NULL) {
        return;
    }
    put(name);
    put(":");
    for (i = 0; i < 2; i++) {
        if (!seen[i] && GetModuleHandleA(names[i]) != NULL) {
            seen[i] = TRUE;
            grown--;
            put(" ");
            put(names[i]);
        }
    }
    if (grown != 0) {
        line(" others", grown);
    }
    put("\r\n");
}

static DWORD WINAPI second(void *argument) {
    HANDLE made;
    DWORD fresh = 0;
    (void)argument;
    made = take("thread.same", "Pro Audio", &group);
    SetLastError(1234u);
    did("thread.same.revert", revert(made));
    take("thread.fresh", "Pro Audio", &fresh);
    line("  other", fresh != group);
    return 7;
}

void entry(void) {
    HANDLE module, made, thread;
    DWORD index = 0, id;
    static const int ranks[] = {-2, 1, 2, 15};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("avrtset: start\r\n");
    modules(NULL);
    SetLastError(1234u);
    module = LoadLibraryA("avrt.dll");
    line("load", module != NULL);
    line("  error", GetLastError());
    modules("modules.load");
    set = (SET)GetProcAddress(module, "AvSetMmThreadCharacteristicsA");
    revert = (REVERT)GetProcAddress(module, "AvRevertMmThreadCharacteristics");
    made = take("first", "Pro Audio", &index);
    group = index;
    modules("modules.set");
    take("twice", "Pro Audio", &index);
    line("  same", index == group);
    thread = CreateThread(NULL, 0, second, NULL, 0, &id);
    WaitForSingleObject(thread, 10000u);
    line("ended", (DWORD)GetThreadPriority(thread));
    SetLastError(1234u);
    did("revert", revert(made));
    SetLastError(1234u);
    did("revert.null", revert(NULL));
    index = 0;
    made = take("lower", "pro audio", &index);
    did("lower.revert", revert(made));
    index = 0;
    made = take("audio", "Audio", &index);
    did("audio.revert", revert(made));
    index = 0;
    take("unknown", "No Such Task", &index);
    index = 0;
    take("empty", "", &index);
    index = 0x7FFFFFFFu;
    take("stranger", "Pro Audio", &index);
    for (i = 0; i < 4; i++) {
        SetLastError(1234u);
        line("before", (DWORD)ranks[i]);
        did("rank", SetThreadPriority(GetCurrentThread(), ranks[i]));
        index = 0;
        made = take("ranked", "Pro Audio", &index);
        SetLastError(1234u);
        did("ranked.revert", revert(made));
    }
    SetThreadPriority(GetCurrentThread(), 0);
    index = 0;
    made = take("inside", "Pro Audio", &index);
    SetLastError(1234u);
    did("inside.highest", SetThreadPriority(GetCurrentThread(), 2));
    SetLastError(1234u);
    did("inside.normal", SetThreadPriority(GetCurrentThread(), 0));
    SetLastError(1234u);
    did("inside.lowest", SetThreadPriority(GetCurrentThread(), -2));
    SetLastError(1234u);
    did("inside.revert", revert(made));
    put("avrtset: end\r\n");
    ExitProcess(42);
}
