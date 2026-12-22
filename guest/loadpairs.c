/*
 * DLL を名前で読み込んだ直後の最後のエラー (体験版 35b2 は dxgi・d3d11・hid・winhttp を名前で読み込む)。
 *
 * 一緒に読み込まれる DLL の初期化が残す値なので、先に読み込まれている DLL で変わる。DLL の全ての二つの組について自分をもう一つ
 * 起こす。子は一つめ ('@' なら無し) を読み込み、最後のエラーを 1234 にして二つめを LoadLibraryA で読み込み、終了コードを、その後の
 * 最後のエラーと、呼ぶ前から読み込まれていた印 (0x40000000) と、読み込めなかった印 (0x20000000) の和にする。
 * 行は一つめの DLL、列は NAMES の順の二つめの DLL。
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
IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

#define MARK 1234u
#define LOADED_BEFORE 0x40000000u
#define MISSING 0x20000000u

static const char *const NAMES[] = {
    "advapi32.dll", "avrt.dll", "combase.dll", "comctl32.dll", "d3d11.dll", "d3d9.dll", "ddraw.dll", "dinput.dll", "dinput8.dll", "dsound.dll",
    "dxgi.dll", "gdi32.dll", "gdiplus.dll", "hid.dll", "imm32.dll", "kernel.appcore.dll", "kernel32.dll", "mpr.dll", "msacm32.dll", "msvfw32.dll",
    "ole32.dll", "oleaut32.dll", "psapi.dll", "quartz.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "user32.dll", "usp10.dll", "uxtheme.dll",
    "version.dll", "winhttp.dll", "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};

static void child(char first, char second) {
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

static DWORD run(char first, char second) {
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

void entry(void) {
    const DWORD many = sizeof NAMES / sizeof NAMES[0];
    const char *at = GetCommandLineA();
    DWORD first, second;
    for (; *at; at++) {
        if (at[0] == '#') {
            child(at[1], at[2]);
        }
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (first = 0; first <= many; first++) {
        put(first == 0 ? "none" : NAMES[first - 1]);
        put("=");
        for (second = 0; second < many; second++) {
            put_short(run((char)('@' + first), (char)('A' + second)));
        }
        put("\r\n");
    }
    put("loadpairs: end\r\n");
    ExitProcess(42);
}
