#include "dwrite.h"
IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
typedef DWORD(WINAPI *ENUMFN)(void *proc, DWORD flags, DWORD param, void *reserved);
typedef HRESULT(WINAPI *MAKE)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef DWORD(WINAPI *INFO)(const WCHAR *name, DWORD type, WCHAR *data, DWORD size);
static void *factory;
static DWORD one(const WCHAR *name, DWORD method) {
    void *got; DWORD r;
    SetLastError(MARK);
    r = SLOT(factory, 22, SUBSTITUTE)(factory, method, name, 0, &got) == 0;
    return r | (GetLastError() == MARK ? 0 : 2);
}
static DWORD WINAPI each(const WCHAR *name, DWORD flags, DWORD param) {
    static const char *const TAILS[] = {"", "-b1", "-bbbbb"};
    WCHAR more[100]; char echo[100]; DWORD i, k;
    (void)flags; (void)param;
    for (i = 0; name[i]; i++) echo[i] = (char)name[i];
    echo[i] = 0; put(echo);
    for (k = 0; k < 3; k++) { DWORD m; const char *t = TAILS[k];
        for (i = 0; name[i]; i++) more[i] = name[i];
        while (*t) more[i++] = (unsigned char)*t++;
        more[i] = 0; put(" ");
        for (m = 0; m < 5; m++) { DWORD v = one(more, m); put(v == 0 ? "n" : v == 1 ? "o" : v == 2 ? "N" : "O"); }
    }
    put("\r\n"); return 1;
}
void entry(void) { void *got; DWORD method = 0; WCHAR name[200], data[100]; const char *p = GetCommandLineA(); INFO info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info = (INFO)GetProcAddress(LoadLibraryA("kernel32.dll"), "GetLocaleInfoEx");
    DWriteCreateFactory(1, &IID_FACTORY, &factory);
    DWriteCreateFactory(2, &IID_FACTORY, &got);
    while (*p && *p != ' ') p++;
    while (*p) {
        DWORD n = 0, k = 0, r; char echo[200];
        while (*p == ' ') p++;
        if (!*p) break;
        if (*p == '@') { ((ENUMFN)GetProcAddress(LoadLibraryA("kernel32.dll"), "EnumSystemLocalesEx"))(each, 3, 0, NULL); break; }
        if (p[0] >= '0' && p[0] <= '5' && p[1] == ':') { method = p[0] - '0'; p += 2; }
        if (p[0] == 'g' && p[1] == ':') { k = 1; p += 2; }
        while (*p && *p != ' ') { echo[n] = *p; name[n++] = (unsigned char)*p++; }
        name[n] = 0; echo[n] = 0;
        SetLastError(MARK);
        r = k ? info(name, 0x5c, data, 100) != 0 : method == 5 ? SLOT(factory, 15, MAKE)(factory, name, NULL, 400, 0, 5, F_ONE, name, &got) == 0 : SLOT(factory, 22, SUBSTITUTE)(factory, method, name, 0, &got) == 0;
        n = GetLastError();
        put(k ? " g:" : " "); put(echo); put(r ? "=ok" : "=no"); put(n == MARK ? "" : "!");
    }
    put("\r\n");
    ExitProcess(42);
}
