/*
 * 後から足した七つの DLL (d3d8・d3dx9_35・d3dx9_43・ksproxy.ax・ksuser・msdmo・olepro32) を名前で読み込んだ直後の最後のエラーと、
 * 一緒に読み込まれる DLL (体験版 35b2 の読み込みの規則に足すもの)。
 *
 * 読み込みごとに自分をもう一つ起こす。
 * - pairs: 子は一つめ ('@' なら無し) を読み込み、最後のエラーを 1234 にして二つめを LoadLibraryA で読み込み、終了コードを、その後の
 *   最後のエラーと、呼ぶ前から読み込まれていた印 (0x40000000) と、読み込めなかった印 (0x20000000) の和にする (guest/loadpairs.c と同じ)。
 *   after の行は二つめの DLL で、列は「無し」と NAMES の順の一つめの DLL。before の行は一つめの DLL で、列は NAMES の順の二つめの DLL。
 * - modules: 子は DLL を読み込み、BESIDE の一つが読み込まれているかを終了コードにする。count は、読み込まれている DLL の全ての数
 *   (実機でも走らせるたびに有ったり無かったりする apphelp は数えない)。
 */
#include "out.h"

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

/* 初めの七つが測る DLL、後は guest/loadpairs.c の一覧。 */
static const char *const NAMES[] = {
    "d3d8.dll", "d3dx9_35.dll", "d3dx9_43.dll", "ksproxy.ax", "ksuser.dll", "msdmo.dll", "olepro32.dll",
    "advapi32.dll", "avrt.dll", "combase.dll", "comctl32.dll", "d3d11.dll", "d3d9.dll", "ddraw.dll", "dinput.dll", "dinput8.dll", "dsound.dll",
    "dxgi.dll", "gdi32.dll", "gdiplus.dll", "hid.dll", "imm32.dll", "kernel.appcore.dll", "kernel32.dll", "mpr.dll", "msacm32.dll", "msvfw32.dll",
    "ole32.dll", "oleaut32.dll", "psapi.dll", "quartz.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "user32.dll", "usp10.dll", "uxtheme.dll",
    "version.dll", "winhttp.dll", "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};
#define MEASURED 7u

static const char *const BESIDE[] = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "combase.dll", "crypt32.dll", "d3d8.dll", "d3d8thk.dll",
    "d3dx9_35.dll", "d3dx9_43.dll", "devobj.dll", "dwmapi.dll", "dxcore.dll", "gdi32.dll", "gdi32full.dll", "imm32.dll",
    "kernel.appcore.dll", "ksproxy.ax", "ksuser.dll", "msdmo.dll", "msvcp_win.dll", "msvcrt.dll", "ole32.dll", "oleaut32.dll",
    "olepro32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shlwapi.dll", "ucrtbase.dll",
    "user32.dll", "win32u.dll", "wintrust.dll",
};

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

void entry(void) {
    const char *at = GetCommandLineA();
    DWORD measured, other;
    for (; *at; at++) {
        if (at[0] == ' ' && at[1] == '#') {
            pair(at[2], at[3]);
        }
        if (at[0] == ' ' && at[1] == '$') {
            beside(at[2], at[3]);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (measured = 0; measured < MEASURED; measured++) {
        put("after ");
        put(NAMES[measured]);
        put("=");
        for (other = 0; other <= COUNT_OF(NAMES); other++) {
            put_short(run('#', (char)('@' + other), (char)('A' + measured)));
        }
        put("\r\nbefore ");
        put(NAMES[measured]);
        put("=");
        for (other = 0; other < COUNT_OF(NAMES); other++) {
            put_short(run('#', (char)('A' + measured), (char)('A' + other)));
        }
        put("\r\n");
    }
    modules('@', "none");
    for (measured = 0; measured < MEASURED; measured++) {
        modules((char)('A' + measured), NAMES[measured]);
    }
    put("loaddx: end\r\n");
    ExitProcess(42);
}
