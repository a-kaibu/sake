/*
 * x64 のプログラムが、DLL を読み込んで関数を名前で引く縦断シナリオ (LoadLibraryExW・LoadLibraryW・LoadLibraryA・GetProcAddress・
 * GetModuleHandleExW・FreeLibrary)。Visual C++ の C の実行時 (winapi_thunks) は、起動で API セットの名前を LOAD_LIBRARY_SEARCH_SYSTEM32 で
 * 読み、新しい関数を引く。名前の並びは SQLite 3.51 の sqlite3.exe に入っているもの。
 *
 * - 名前ごとの、ハンドルの有無と最後のエラー、kernel32・kernelbase のどちらのハンドルか。
 * - 引いた関数は x64 の呼び出し規約で呼べ、64 ビットの値を受け渡す。
 * - 32 ビットの版だけが export する名前は無く、x64 の版だけの名前は在る。
 */
#include "out.h"

typedef unsigned long long QWORD;
typedef const unsigned short *LPCWSTR;
typedef void *PROC;
typedef DWORD(WINAPI *FLS_ALLOC)(void *callback);
typedef void *(WINAPI *FLS_GET)(DWORD index);
typedef BOOL(WINAPI *FLS_SET)(DWORD index, void *value);
typedef BOOL(WINAPI *FLS_FREE)(DWORD index);
typedef BOOL(WINAPI *SECTION_INIT)(void *section, DWORD spin, DWORD flags);
typedef int(WINAPI *LENGTH)(const char *text);

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryW(LPCWSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, LPCWSTR name, HANDLE *module);
IMPORT PROC WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);

#define MARK 1234u
#define SEARCH_SYSTEM32 0x800u

static const LPCWSTR names[] = {
    L"kernel32",
    L"kernelbase",
    L"api-ms-win-appmodel-runtime-l1-1-2",
    L"api-ms-win-core-datetime-l1-1-1",
    L"api-ms-win-core-fibers-l1-1-2",
    L"api-ms-win-core-file-l1-2-2",
    L"api-ms-win-core-file-l1-2-4",
    L"api-ms-win-core-file-l2-1-4",
    L"api-ms-win-core-localization-l1-2-1",
    L"api-ms-win-core-localization-obsolete-l1-2-0",
    L"api-ms-win-core-processthreads-l1-1-2",
    L"api-ms-win-core-string-l1-1-0",
    L"api-ms-win-core-synch-l1-2-0",
    L"api-ms-win-core-sysinfo-l1-2-1",
    L"api-ms-win-core-xstate-l2-1-0",
    L"nosuch-sake-module",
};

static HANDLE kernel32, kernelbase;

static void put_wide(LPCWSTR text) {
    char narrow[64];
    DWORD i;
    for (i = 0; text[i] != 0 && i + 1 < sizeof narrow; i++) {
        narrow[i] = (char)text[i];
    }
    narrow[i] = 0;
    put(narrow);
}

static void put_error(void) {
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void put_module(HANDLE module) {
    put(module == NULL ? " null" : module == kernel32 ? " kernel32" : module == kernelbase ? " kernelbase" : " other");
}

static void load(LPCWSTR name) {
    HANDLE module;
    SetLastError(MARK);
    module = LoadLibraryExW(name, NULL, SEARCH_SYSTEM32);
    put("load ");
    put_wide(name);
    put_module(module);
    put_error();
    if (module != NULL) {
        SetLastError(MARK);
        put("  free ");
        put(FreeLibrary(module) ? "ok" : "failed");
        put_error();
    }
}

static PROC find(const char *label, HANDLE module, const char *name) {
    PROC found;
    SetLastError(MARK);
    found = GetProcAddress(module, name);
    put("proc ");
    put(label);
    put(" ");
    put(name);
    put(found == NULL ? " null" : " found");
    put_error();
    return found;
}

static void call_found(void) {
    static QWORD section[8];
    FLS_ALLOC alloc = (FLS_ALLOC)find("kernelbase", kernelbase, "FlsAlloc");
    FLS_GET get = (FLS_GET)find("kernelbase", kernelbase, "FlsGetValue");
    FLS_SET set = (FLS_SET)find("kernelbase", kernelbase, "FlsSetValue");
    FLS_FREE release = (FLS_FREE)find("kernel32", kernel32, "FlsFree");
    SECTION_INIT init = (SECTION_INIT)find("kernelbase", kernelbase, "InitializeCriticalSectionEx");
    LENGTH measure = (LENGTH)find("kernel32", kernel32, "lstrlenA");
    DWORD index = alloc(NULL);
    QWORD value;
    line("call.set", (DWORD)set(index, (void *)0x123456789ABCDEF0ull));
    value = (QWORD)get(index);
    line("call.get.high", (DWORD)(value >> 32));
    line("call.get.low", (DWORD)value);
    line("call.free", (DWORD)release(index));
    line("call.init", (DWORD)init(section, 4000, 0));
    line("call.length", (DWORD)measure("seven.."));
}

/* 暗い色の関数は名前が無いので、序数で引いて呼ぶ。 */
typedef void(WINAPI *RefreshImmersiveColorPolicyState_t)(void);
typedef BOOL(WINAPI *ShouldAppsUseDarkMode_t)(void);
typedef int(WINAPI *SetPreferredAppMode_t)(int mode);
typedef void(WINAPI *FlushMenuThemes_t)(void);

static void dark(void) {
    HANDLE theme = LoadLibraryW(L"uxtheme.dll");
    RefreshImmersiveColorPolicyState_t RefreshImmersiveColorPolicyState = (RefreshImmersiveColorPolicyState_t)GetProcAddress(theme, (const char *)104ull);
    ShouldAppsUseDarkMode_t ShouldAppsUseDarkMode = (ShouldAppsUseDarkMode_t)GetProcAddress(theme, (const char *)132ull);
    SetPreferredAppMode_t SetPreferredAppMode = (SetPreferredAppMode_t)GetProcAddress(theme, (const char *)135ull);
    FlushMenuThemes_t FlushMenuThemes = (FlushMenuThemes_t)GetProcAddress(theme, (const char *)136ull);
    RefreshImmersiveColorPolicyState();
    line("dark.before", ShouldAppsUseDarkMode() != 0);
    line("dark.mode", SetPreferredAppMode(1));
    line("dark.again", SetPreferredAppMode(0));
    FlushMenuThemes();
}

/* 序数で引く: 名前の無い序数 (uxtheme の暗い色の関数) は在り、表の外の番号は無い。 */
static void ordinals(void) {
    static const unsigned short numbers[] = {49, 133, 135, 0x7000};
    HANDLE theme = LoadLibraryW(L"uxtheme.dll");
    DWORD i;
    for (i = 0; i < sizeof numbers / sizeof numbers[0]; i++) {
        SetLastError(MARK);
        line("ordinal", numbers[i]);
        line("ordinal.found", GetProcAddress(theme, (const char *)(unsigned long long)numbers[i]) != NULL);
        line("ordinal.error", GetLastError());
    }
}

static void handles(void) {
    HANDLE module = (HANDLE)1;
    SetLastError(MARK);
    line("handle.exe", (DWORD)GetModuleHandleExW(0, NULL, &module));
    line("handle.exe.same", module == GetModuleHandleW(NULL));
    SetLastError(MARK);
    put("handle.kernel32 ");
    put(GetModuleHandleExW(0, L"kernel32.dll", &module) ? "ok" : "failed");
    put_module(module);
    put_error();
    module = (HANDLE)1;
    SetLastError(MARK);
    put("handle.missing ");
    put(GetModuleHandleExW(0, L"nosuch-sake-module.dll", &module) ? "ok" : "failed");
    put_module(module);
    put_error();
    SetLastError(MARK);
    put("load.w");
    put_module(LoadLibraryW(L"kernel32.dll"));
    put_error();
    SetLastError(MARK);
    put("load.a");
    put_module(LoadLibraryA("KERNEL32"));
    put_error();
    SetLastError(MARK);
    put("load.a.missing");
    put_module(LoadLibraryA("nosuch-sake-module.dll"));
    put_error();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64proc: start\r\n");
    kernel32 = GetModuleHandleW(L"kernel32.dll");
    kernelbase = GetModuleHandleW(L"kernelbase.dll");
    line("modules", kernel32 != NULL && kernelbase != NULL && kernel32 != kernelbase);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        load(names[i]);
    }
    call_found();
    find("kernelbase", kernelbase, "WaitOnAddress");
    find("kernel32", kernel32, "WaitOnAddress");
    find("kernel32", kernel32, "InterlockedIncrement");
    find("kernel32", kernel32, "RtlVirtualUnwind");
    find("kernel32", kernel32, "NoSuchSakeFunction");
    find("exe", NULL, "NoSuchSakeFunction");
    handles();
    ordinals();
    dark();
    put("x64proc: end\r\n");
    ExitProcess(42);
}
