/* 読み込まれている全ての DLL。 */
#include "dwrite.h"
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
typedef BOOL(WINAPI *ENUMFN)(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
typedef HRESULT(WINAPI *CREATEFN)(DWORD type, const GUID *iid, void **factory);
static HANDLE modules[256];
static void list(const char *tag) {
    DWORD needed = 0, i;
    char name[300];
    ((ENUMFN)GetProcAddress(GetModuleHandleA("kernel32.dll"), "K32EnumProcessModules"))((HANDLE)0xffffffffu, modules, sizeof modules, &needed);
    for (i = 0; i < needed / 4; i++) {
        name[0] = 0;
        GetModuleFileNameA(modules[i], name, sizeof name);
        put(tag); put(" "); put(name); put("\r\n");
    }
}
void entry(void) {
    HANDLE module;
    void *factory = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    list("before");
    module = LoadLibraryA("dwrite.dll");
    list("loaded");
    line("factory", (DWORD)((CREATEFN)GetProcAddress(module, "DWriteCreateFactory"))(0, &IID_FACTORY, &factory));
    list("factory");
    release(factory);
    FreeLibrary(module);
    list("freed");
    ExitProcess(42);
}
