/*
 * 名前で読み込んだ DLL の、直後の最後のエラーと一緒に読み込まれる DLL を測るゲストの本体 (guest/loaddx.c・guest/loadd2d.c)。
 *
 * 読み込む側は、測る DLL を頭に並べた NAMES とその数 MEASURED、一緒に読み込まれるかを尋ねる BESIDE、終わりの行 ENDING を決めてから読み込む。
 * 読み込みごとに自分をもう一つ起こす。
 * - pairs: 子は一つめ ('@' なら無し) を読み込み、最後のエラーを 1234 にして二つめを LoadLibraryA で読み込み、終了コードを、その後の
 *   最後のエラーと、呼ぶ前から読み込まれていた印 (0x40000000) と、読み込めなかった印 (0x20000000) の和にする (guest/loadpairs.c と同じ)。
 *   after の行は二つめの DLL で、列は「無し」と NAMES の順の一つめの DLL。before の行は一つめの DLL で、列は NAMES の順の二つめの DLL。
 * - modules: 子は DLL を読み込み、BESIDE の一つが読み込まれているかを終了コードにする。count は、読み込まれている DLL の全ての数
 *   (実機でも走らせるたびに有ったり無かったりする apphelp は数えない)。
 * AFTER_ONLY を決めた側は after の行だけを書き、BESIDE を持たない。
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
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

#define MARK 1234u
#define LOADED_BEFORE 0x40000000u
#define MISSING 0x20000000u
#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

static void pair(char first, char second) {
    DWORD index = (DWORD)(second - 'A');
    DWORD marks;
    if (first != '@') {
        LoadLibraryA(NAMES[first - 'A']);
    }
    marks = GetModuleHandleA(NAMES[index]) != NULL ? LOADED_BEFORE : 0;
    SetLastError(MARK);
    if (LoadLibraryA(NAMES[index]) == NULL) {
        marks |= MISSING;
    }
    ExitProcess(GetLastError() + marks);
}

#ifndef AFTER_ONLY
static void beside(char loaded, char asked) {
    static HANDLE modules[400];
    DWORD needed = 0;
    if (loaded != '@') {
        LoadLibraryA(NAMES[loaded - 'A']);
    }
    if (asked != '@') {
        ExitProcess(GetModuleHandleA(BESIDE[asked - 'A']) != NULL);
    }
    EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed);
    ExitProcess(needed / 4u - (GetModuleHandleA("apphelp.dll") != NULL));
}
#endif

static DWORD run(char kind, char first, char second) {
    static char command[0x400];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION made;
    DWORD code = 0;
    DWORD length;
    command[0] = '"';
    length = 1 + GetModuleFileNameA(NULL, command + 1, sizeof command - 16);
    command[length++] = '"';
    command[length++] = ' ';
    command[length++] = kind;
    command[length++] = first;
    command[length++] = second;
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

/* 0x の無い、先の 0 の無い 16 進。 */
static void put_short(DWORD value) {
    char digits[10];
    int at = 9;
    digits[at] = 0;
    do {
        DWORD nibble = value & 0xFu;
        digits[--at] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
        value >>= 4;
    } while (value != 0);
    put(" ");
    put(digits + at);
}

#ifndef AFTER_ONLY
static void modules(char loaded, const char *name) {
    DWORD i;
    put("modules ");
    put(name);
    put("=");
    for (i = 0; i < COUNT_OF(BESIDE); i++) {
        if (run('$', loaded, (char)('A' + i)) != 0) {
            put(" ");
            put(BESIDE[i]);
        }
    }
    put(" count");
    put_short(run('$', loaded, '@'));
    put("\r\n");
}
#endif

void entry(void) {
    const char *at = GetCommandLineA();
    DWORD measured, other;
    for (; *at; at++) {
        if (at[0] == ' ' && at[1] == '#') {
            pair(at[2], at[3]);
        }
#ifndef AFTER_ONLY
        if (at[0] == ' ' && at[1] == '$') {
            beside(at[2], at[3]);
        }
#endif
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (measured = 0; measured < MEASURED; measured++) {
        put("after ");
        put(NAMES[measured]);
        put("=");
        for (other = 0; other <= COUNT_OF(NAMES); other++) {
            put_short(run('#', (char)('@' + other), (char)('A' + measured)));
        }
        put("\r\n");
#ifndef AFTER_ONLY
        put("before ");
        put(NAMES[measured]);
        put("=");
        for (other = 0; other < COUNT_OF(NAMES); other++) {
            put_short(run('#', (char)('A' + measured), (char)('A' + other)));
        }
        put("\r\n");
#endif
    }
#ifndef AFTER_ONLY
    modules('@', "none");
    for (measured = 0; measured < MEASURED; measured++) {
        modules((char)('A' + measured), NAMES[measured]);
    }
#endif
    put(ENDING);
    ExitProcess(42);
}
