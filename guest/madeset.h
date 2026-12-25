/*
 * COM の物を作った後に読み込まれている DLL を測るゲストの本体 (guest/commods.c・guest/soundmods.c)。guest/deedmods.c は、物を作らない
 * 関数を呼んだ後を測るのに使う。
 *
 * 読み込む側は、作る物の名前 LABELS、尋ねる DLL の名前 NAMES (64 個まで)、作る関数 make、放した後の片付け finish、物の番号
 * which を放した後も書くか RELEASES(which)、終わりの行 ENDING を決めてから読み込む。exe・ntdll・kernel32・kernelbase・psapi (このゲストが取り込む) は NAMES に書かず、count にだけ
 * 数える。段ごとに自分をもう一つ起こす。子は物を作り (released の行なら Release と finish もして)、NAMES の一つが読み込まれているかを
 * 終了コードにする。count は、読み込まれている DLL の全ての数 (実機でも走らせるたびに有ったり無かったりする apphelp は数えない)。
 * made は作る関数の答え。MASKED を決めて読み込めば、NAMES の 31 個ずつをまとめて、読み込まれている印の並びを終了コードにする (物の種類が多いゲスト)。
 */

typedef struct {
    DWORD size;
    DWORD unused[16];
} STARTUPINFOA;

typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;

IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

typedef DWORD(WINAPI *REFFN)(void *self);

/* 子: 用意してから which の物を作り、段 stage ('m' は作った答え、'c' は作った後、'r' は放した後) の、名前 asked の答え。 */
static void child(char which, char stage, char asked) {
    static HANDLE modules[400];
    void *object = NULL;
    DWORD needed = 0;
    HRESULT made;
    made = make((DWORD)(which - 'A'), &object);
    if (stage == 'm') {
        ExitProcess((DWORD)made);
    }
    if (stage == 'r') {
        ((REFFN)(*(void ***)object)[2])(object);
        finish();
    }
#ifdef MASKED
    if (asked != '@') {
        DWORD i, first = (DWORD)(asked - 'A') * MASKED, set = 0;
        for (i = 0; i < MASKED && first + i < COUNT_OF(NAMES); i++) {
            set |= (DWORD)(GetModuleHandleA(NAMES[first + i]) != NULL) << i;
        }
        ExitProcess(set);
    }
#else
    if (asked != '@') {
        ExitProcess(GetModuleHandleA(NAMES[asked - 'A']) != NULL);
    }
#endif
    EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed);
    ExitProcess(needed / 4u - (GetModuleHandleA("apphelp.dll") != NULL));
}

static DWORD run(char which, char stage, char asked) {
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
    command[length++] = stage;
    command[length++] = asked;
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

static void modules_of(DWORD which, char stage, const char *name) {
    DWORD i;
#ifdef MASKED
    DWORD set = 0;
#endif
    put(LABELS[which]);
    put(name);
    put("=");
#ifdef MASKED
    for (i = 0; i < COUNT_OF(NAMES); i++) {
        if (i % MASKED == 0) {
            set = run((char)('A' + which), stage, (char)('A' + i / MASKED));
        }
        if (set >> i % MASKED & 1) {
            put(" ");
            put(NAMES[i]);
        }
    }
#else
    for (i = 0; i < COUNT_OF(NAMES); i++) {
        if (run((char)('A' + which), stage, (char)('A' + i)) != 0) {
            put(" ");
            put(NAMES[i]);
        }
    }
#endif
    put(" count ");
    put_hex(run((char)('A' + which), stage, '@'));
    put("\r\n");
}

void entry(void) {
    const char *at = GetCommandLineA();
    DWORD which;
    for (; *at; at++) {
        if (at[0] == ' ' && at[1] == '#') {
            child(at[2], at[3], at[4]);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (which = 0; which < COUNT_OF(LABELS); which++) {
        put(LABELS[which]);
        put(".");
        line("made", run((char)('A' + which), 'm', '@'));
        modules_of(which, 'c', ".created");
        if (RELEASES(which)) {
            modules_of(which, 'r', ".released");
        }
    }
    put(ENDING);
    ExitProcess(42);
}
