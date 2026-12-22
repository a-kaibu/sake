/*
 * CoCreateInstance で DirectSound・DirectSound8・FilterGraph を作った後に読み込まれている DLL (体験版 a3fd は FilterGraph を作った後に
 * DLL を名前で読み込む)。
 *
 * 段ごとに自分をもう一つ起こす。子は CoInitialize の後にクラスを作り (released の行なら Release と CoUninitialize もして)、NAMES の一つが
 * 読み込まれているかを終了コードにする。count は、読み込まれている DLL の全ての数 (実機でも走らせるたびに有ったり無かったりする
 * apphelp は数えない)。made は CoCreateInstance の答え。
 *
 * FilterGraph の released は書かない。実機では CoUninitialize から戻った後も別のスレッドが quartz などを降ろし続け、見る時で変わる。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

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
IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

typedef DWORD(WINAPI *REFFN)(void *self);

#define COUNT_OF(list) (sizeof(list) / sizeof(list)[0])

static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID CLASSES[] = {
    {0x47d4d946, 0x62e8, 0x11cf, {0x93, 0xbc, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}},
    {0x3901cc3f, 0x84b5, 0x4fa4, {0xba, 0x35, 0xaa, 0x81, 0x72, 0xb8, 0xa0, 0x9b}},
    {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}},
};
static const char *const LABELS[] = {"dsound", "dsound8", "graph"};
#define GRAPH 2u

static const char *const NAMES[] = {
    "advapi32.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "clbcatq.dll", "combase.dll", "comctl32.dll",
    "coremessaging.dll", "crypt32.dll", "cryptbase.dll", "d3d9.dll", "ddraw.dll", "devenum.dll", "devobj.dll", "dsound.dll", "dwmapi.dll",
    "dxcore.dll", "dxgi.dll", "gdi32.dll", "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "mfperfhelper.dll", "mmdevapi.dll", "msacm32.dll",
    "msctf.dll", "msdmo.dll", "msvcp_win.dll", "msvcrt.dll", "msvfw32.dll", "ntmarta.dll", "ole32.dll", "oleaut32.dll", "powrprof.dll", "propsys.dll",
    "psapi.dll", "quartz.dll", "resampledmo.dll", "rpcrt4.dll", "sechost.dll", "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll",
    "textinputframework.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "uxtheme.dll", "version.dll", "win32u.dll", "windows.storage.dll",
    "winmm.dll", "winmmbase.dll", "wintrust.dll", "wldp.dll", "ws2_32.dll",
};

/* 子: クラス which を作り、段 stage ('m' は作った答え、'c' は作った後、'r' は放した後) の、名前 asked の答え。 */
static void child(char which, char stage, char asked) {
    static HANDLE modules[400];
    void *object = NULL;
    DWORD needed = 0;
    HRESULT made;
    CoInitialize(NULL);
    made = CoCreateInstance(&CLASSES[which - 'A'], NULL, 1, &IID_UNKNOWN, &object);
    if (stage == 'm') {
        ExitProcess((DWORD)made);
    }
    if (stage == 'r') {
        ((REFFN)(*(void ***)object)[2])(object);
        CoUninitialize();
    }
    if (asked != '@') {
        ExitProcess(GetModuleHandleA(NAMES[asked - 'A']) != NULL);
    }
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
    put(LABELS[which]);
    put(name);
    put("=");
    for (i = 0; i < COUNT_OF(NAMES); i++) {
        if (run((char)('A' + which), stage, (char)('A' + i)) != 0) {
            put(" ");
            put(NAMES[i]);
        }
    }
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
    for (which = 0; which < COUNT_OF(CLASSES); which++) {
        put(LABELS[which]);
        put(".");
        line("made", run((char)('A' + which), 'm', '@'));
        modules_of(which, 'c', ".created");
        if (which != GRAPH) {
            modules_of(which, 'r', ".released");
        }
    }
    put("commods: end\r\n");
    ExitProcess(42);
}
