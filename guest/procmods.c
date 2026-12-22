#include "out.h"

/*
 * EnumProcessModules の縦断シナリオ (体験版 35b2): 小さい入れ物・NULL のプロセスの答え、先頭の三つの順と kernelbase、DLL を読み込んだ後と
 * ウィンドウ・COM・DXGI・Direct3D 11・ソケットを作った後に読み込まれている DLL。並びは実機でも走らせるたびに変わるので、
 * 他は名前の集まりだけを書く。apphelp は実機でも走らせるたびに有ったり無かったりするので数えない。
 */

typedef struct { DWORD style; void *proc; int class_extra, window_extra; HANDLE instance, icon, cursor, brush; LPCSTR menu, name; } WINDOWCLASS;
typedef struct { DWORD a; unsigned short b, c; unsigned char d[8]; } GUID;

IMPORT BOOL WINAPI EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

static const char *const NAMES[] = {
    "advapi32", "bcryptprimitives", "cfgmgr32", "combase", "crypt32", "d3d10warp", "d3d11", "directxdatabasehelper", "dxcore", "dxgi",
    "gdi32", "gdi32full", "imm32", "kernel.appcore", "msctf", "msvcp_win", "msvcrt", "mswsock", "ole32", "oleacc", "oleaut32",
    "powrprof", "psapi", "rpcrt4", "sechost", "shell32", "textinputframework", "ucrtbase", "umpdc", "user32", "uxtheme", "win32u", "ws2_32",
};

static HANDLE modules[400];
static HANDLE user, window;

static DWORD holds(HANDLE module, DWORD many) {
    DWORD i, found = 0;
    for (i = 0; i < many; i++) {
        found += module != NULL && modules[i] == module;
    }
    return found;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

/* 読み込まれている名前の集まりと、一覧の中の名前を知らないものの数。 */
static void stage(const char *name) {
    DWORD needed = 0, many, i, known = 4, twice = 0;
    SetLastError(1234u);
    result(name, (DWORD)EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed));
    many = needed / 4u;
    line("  first_four", modules[0] == GetModuleHandleA(NULL) && modules[1] == GetModuleHandleA("ntdll.dll") && modules[2] == GetModuleHandleA("kernel32.dll")
        && holds(GetModuleHandleA("kernelbase.dll"), many) == 1);
    put(" ");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        static char file[40];
        DWORD k, count;
        for (k = 0; NAMES[i][k]; k++) {
            file[k] = NAMES[i][k];
        }
        file[k] = '.';
        file[k + 1] = 'd';
        file[k + 2] = 'l';
        file[k + 3] = 'l';
        file[k + 4] = 0;
        count = holds(GetModuleHandleA(file), many);
        if (count != 0) {
            put(" ");
            put(NAMES[i]);
        }
        known += count;
        twice += count > 1;
    }
    put("\r\n");
    line("  unknown", many - known - holds(GetModuleHandleA("apphelp.dll"), many));
    line("  twice", twice);
}

static void sizes(void) {
    DWORD needed = 0, again = 0;
    SetLastError(1234u);
    result("whole", (DWORD)EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed));
    modules[0] = NULL;
    modules[1] = (HANDLE)0xCCCCCCCCu;
    result("one", (DWORD)EnumProcessModules(GetCurrentProcess(), modules, 4, &again));
    line("  same_need", again == needed);
    line("  first", modules[0] == GetModuleHandleA(NULL));
    line("  second", (DWORD)modules[1]);
    modules[0] = (HANDLE)0xCCCCCCCCu;
    result("none", (DWORD)EnumProcessModules(GetCurrentProcess(), modules, 0, &again));
    line("  same_need", again == needed);
    line("  first", (DWORD)modules[0]);
    result("odd", (DWORD)EnumProcessModules(GetCurrentProcess(), modules, 7, &again));
    line("  same_need", again == needed);
    line("  first", modules[0] == GetModuleHandleA(NULL));
    line("  second", (DWORD)modules[1]);
    result("null", (DWORD)EnumProcessModules(NULL, modules, 4, &again));
}

static void make_window(void) {
    typedef unsigned short (WINAPI *REGISTER)(WINDOWCLASS *);
    typedef HANDLE (WINAPI *CREATE)(DWORD, LPCSTR, LPCSTR, DWORD, int, int, int, int, HANDLE, HANDLE, HANDLE, void *);
    static WINDOWCLASS given;
    given.proc = GetProcAddress(user, "DefWindowProcA");
    given.instance = GetModuleHandleA(NULL);
    given.name = "procmods";
    ((REGISTER)GetProcAddress(user, "RegisterClassA"))(&given);
    window = ((CREATE)GetProcAddress(user, "CreateWindowExA"))(0, "procmods", "procmods", 0x80000000u, 0, 0, 200, 100, NULL, NULL, given.instance, NULL);
}

static void make_device(void) {
    typedef DWORD (WINAPI *FACTORY)(const GUID *, void **);
    typedef DWORD (WINAPI *DEVICE)(void *, DWORD, HANDLE, DWORD, const DWORD *, DWORD, DWORD, void **, DWORD *, void **);
    static const GUID factory = {0x770aae78, 0xf26f, 0x4dba, {0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87}};
    void *made = NULL, *context = NULL;
    DWORD level = 0;
    HANDLE library = LoadLibraryA("dxgi.dll");
    stage("dxgi");
    line("factory", ((FACTORY)GetProcAddress(library, "CreateDXGIFactory1"))(&factory, &made));
    stage("factory.modules");
    library = LoadLibraryA("d3d11.dll");
    stage("d3d11");
    line("device", ((DEVICE)GetProcAddress(library, "D3D11CreateDevice"))(NULL, 5, NULL, 0, NULL, 0, 7, &made, &level, &context));
    stage("device.modules");
}

static void make_socket(void) {
    typedef DWORD (WINAPI *STARTUP)(DWORD, void *);
    typedef DWORD (WINAPI *SOCKET)(DWORD, DWORD, DWORD);
    static char data[600];
    HANDLE library = LoadLibraryA("ws2_32.dll");
    stage("ws2_32");
    line("startup", ((STARTUP)GetProcAddress(library, "WSAStartup"))(0x202, data));
    stage("startup.modules");
    line("socket", ((SOCKET)GetProcAddress(library, "socket"))(2, 2, 17) != 0xFFFFFFFFu);
    stage("socket.modules");
}

void entry(void) {
    typedef DWORD (WINAPI *INITIALIZE)(void *, DWORD);
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    sizes();
    stage("start");
    user = LoadLibraryA("user32.dll");
    stage("user32");
    library = LoadLibraryA("ole32.dll");
    stage("ole32");
    line("initialize", ((INITIALIZE)GetProcAddress(library, "CoInitializeEx"))(NULL, 2));
    stage("initialize.modules");
    make_window();
    stage("window");
    ((BOOL (WINAPI *)(HANDLE, int))GetProcAddress(user, "ShowWindow"))(window, 1);
    stage("show");
    make_device();
    make_socket();
    put("procmods: end\r\n");
    ExitProcess(42);
}
