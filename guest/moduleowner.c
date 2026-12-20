/* Native GetModuleHandleExW observation: the paired flags mean address
 * ownership without changing refcounts. Output contains no addresses.
 * h/p retain the separate observed scenarios. With no arguments the normal
 * Windows/Sake CLI comparison runs both, with identical error markers. */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const unsigned short *address, HANDLE *module);
IMPORT LPVOID WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD marker(void);
IMPORT HANDLE WINAPI LoadImageA(HANDLE instance, LPCSTR name, DWORD type, int cx, int cy, DWORD flags);

#define FROM_ADDRESS_UNCHANGED_REFCOUNT 0x6u
#define SLOT_CANARY ((HANDLE)(DWORD)0x55667788u)
#define BEFORE 0x11223344u
#define AFTER 0x99aabbccu

static const unsigned short dll_name[] = L"capture_owner_image.dll";

struct Slot {
    DWORD before;
    HANDLE module;
    DWORD after;
};

_Static_assert(sizeof(struct Slot) == 12, "the probe uses an i386 pointer-sized output slot");

static void field(const char *key, DWORD value) {
    put(key);
    put_hex(value);
}

static void observe(const char *row, const void *address, HANDLE expected, DWORD error_marker) {
    struct Slot result = {BEFORE, SLOT_CANARY, AFTER};
    BOOL ok;
    DWORD error;
    SetLastError(error_marker);
    ok = GetModuleHandleExW(FROM_ADDRESS_UNCHANGED_REFCOUNT, (const unsigned short *)address, &result.module);
    error = GetLastError();
    field(row, (DWORD)(ok != FALSE));
    field(" owner=", (DWORD)(expected != NULL && result.module == expected));
    field(" null=", (DWORD)(result.module == NULL));
    field(" replaced=", (DWORD)(result.module != SLOT_CANARY));
    field(" canaries=", (DWORD)(result.before == BEFORE && result.after == AFTER));
    field(" error=", error);
    put("\r\n");
}

static void images(void) {
    HANDLE exe = GetModuleHandleW(NULL);
    HANDLE dll = GetModuleHandleW(dll_name);
    void *symbol;
    if (exe == NULL || dll == NULL || exe == dll || (const void *)images == exe || marker() != 0x4d4f444cu)
        ExitProcess(44);
    symbol = GetProcAddress(dll, "marker");
    if (symbol == NULL || symbol == dll)
        ExitProcess(44);
    observe("exe ok=", (const void *)images, exe, 0xdead);
    observe("dll ok=", symbol, dll, 0xbeef);
    /* 資源のディレクトリの無い DLL の資源も、実行ファイルと同じく NULL と ERROR_RESOURCE_DATA_NOT_FOUND。 */
    SetLastError(1234u);
    field("dll.image=", (DWORD)LoadImageA(dll, (LPCSTR)1, 1u, 0, 0, 0));
    field(" error=", GetLastError());
    put("\r\n");
}

static void private_page(void) {
    void *page = VirtualAlloc(NULL, 4096, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if (page == NULL)
        ExitProcess(44);
    observe("private ok=", page, NULL, 0xcafe);
    if (!VirtualFree(page, 0, MEM_RELEASE))
        ExitProcess(44);
}

void entry(void) {
    const char *command = GetCommandLineA();
    DWORD n = length(command);
    char mode = n >= 2 && command[n - 2] == ' ' ? command[n - 1] : 0;
    if (mode && mode != 'h' && mode != 'p')
        ExitProcess(43);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (mode != 'p')
        images();
    if (mode != 'h')
        private_page();
    ExitProcess(42);
}
