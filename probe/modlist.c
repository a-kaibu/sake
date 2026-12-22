#include "out.h"
typedef struct { DWORD cb; char * a, b, c; DWORD n[8]; unsigned short s, r2; void *r; HANDLE in, out, err; } START;
typedef struct { HANDLE process, thread; DWORD pid, tid; } INFO;
IMPORT BOOL WINAPI CreateProcessA(LPCSTR app, char * line, void *pa, void *ta, BOOL inherit, DWORD flags, void *env, LPCSTR dir, START *start, INFO *info);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE h, DWORD ms);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE m);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI K32EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
static HANDLE modules[400];
static char name[300], self[300], text[400];
static START start;
static INFO info;
static void names(const char *label) {
    DWORD needed = 0, i, k, from;
    K32EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed);
    put(label);
    for (i = 0; i < needed / 4; i++) {
        GetModuleFileNameA(modules[i], name, 300);
        for (k = 0, from = 0; name[k]; k++) if (name[k] == '\\') from = k + 1;
        put(" ");
        put(i ? name + from : "exe");
    }
    put("\r\n");
}
static const char *const SETS[] = {
    "", "advapi32", "combase", "comctl32", "comdlg32", "crypt32", "d3d11", "d3d9", "dbghelp", "ddraw", "dinput8", "dnsapi", "dsound", "dxgi", "gdi32", "gdiplus",
    "hid", "imm32", "iphlpapi", "mpr", "msimg32", "msvcrt", "mswsock", "netapi32", "ole32", "oleaut32", "oledlg", "opengl32", "psapi", "riched20", "riched32", "setupapi", "shcore",
    "shell32", "shlwapi", "urlmon", "user32", "usp10", "uxtheme", "version", "winhttp", "wininet", "winmm", "winspool.drv", "ws2_32", "wsock32", "wtsapi32", "xinput1_3", "xinput1_4", "xinput9_1_0", "dwmapi",
    "user32 ws2_32", "ws2_32 user32", "ole32 shell32", "shell32 ole32", "d3d11 dsound", "dsound d3d11", "gdi32 user32 advapi32 shell32 ole32 oleaut32 winmm", "advapi32 user32 gdi32 winmm ole32 shell32 oleaut32",
    "hid user32 version ole32 shlwapi advapi32 gdi32 shell32 opengl32 winmm ws2_32 oleaut32 imm32 dnsapi iphlpapi winhttp",
};
void entry(void) {
    char *line = (char *)GetCommandLineA();
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (*line == '@') {
        line++;
        put("load");
        put(line);
        put("\r\n");
        while (*line) {
            HANDLE m;
            while (*line == ' ') line++;
            for (k = 0; *line && *line != ' '; k++) text[k] = *line++;
            text[k] = 0;
            if (!k) break;
            m = LoadLibraryA(text);
            if (!m) { put(" missing "); put(text); put("\r\n"); }
        }
        names(" list");
        ExitProcess(0);
    }
    GetModuleFileNameA(NULL, self, 300);
    for (i = 0; i < sizeof SETS / sizeof SETS[0]; i++) {
        const char *s = SETS[i];
        text[0] = '@'; text[1] = ' ';
        for (k = 0; s[k]; k++) text[k + 2] = s[k];
        text[k + 2] = 0;
        for (k = 0; k < sizeof start; k++) ((char *)&start)[k] = 0;
        start.cb = sizeof start; start.n[7] = 0x100; start.in = out; start.out = out; start.err = out;
        if (!CreateProcessA(self, text, NULL, NULL, TRUE, 0, NULL, NULL, &start, &info)) { put("create failed\r\n"); continue; }
        WaitForSingleObject(info.process, 20000);
        CloseHandle(info.process); CloseHandle(info.thread);
    }
    ExitProcess(42);
}
