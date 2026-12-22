#include "dwrite.h"
IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
typedef DWORD(WINAPI *INFO)(const WCHAR *name, DWORD type, WCHAR *data, DWORD size);
void entry(void) {
    void *factory; void *got; WCHAR name[200], data[100]; const char *p = GetCommandLineA(); INFO info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    info = (INFO)GetProcAddress(LoadLibraryA("kernel32.dll"), "GetLocaleInfoEx");
    DWriteCreateFactory(1, &IID_FACTORY, &factory);
    DWriteCreateFactory(2, &IID_FACTORY, &got);
    while (*p && *p != ' ') p++;
    while (*p) {
        DWORD n = 0, k = 0, r; char echo[200];
        while (*p == ' ') p++;
        if (!*p) break;
        if (p[0] == 'g' && p[1] == ':') { k = 1; p += 2; }
        while (*p && *p != ' ') { echo[n] = *p; name[n++] = (unsigned char)*p++; }
        name[n] = 0; echo[n] = 0;
        SetLastError(MARK);
        r = k ? info(name, 0x5c, data, 100) != 0 : SLOT(factory, 22, SUBSTITUTE)(factory, 0, name, 0, &got) == 0;
        n = GetLastError();
        put(k ? " g:" : " "); put(echo); put(r ? "=ok" : "=no"); put(n == MARK ? "" : "!");
    }
    put("\r\n");
    ExitProcess(42);
}
