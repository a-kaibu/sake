/*
 * 完全な名前の DLL を LOAD_LIBRARY_SEARCH_* の旗で読み込むことを確かめるゲスト。Notepad++ はプラグインの DLL を
 * LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS (0x1100) で読み込む。
 *
 * 資源の DLL を実行ファイルの下のディレクトリへ書き出し、旗ごとに、読めるか、最後のエラー、読み込んだ DLL の
 * 場所を書く。32bit では依存の DLL (plugtop.dll が import する plugbase.dll) をどこから探すかも確かめる。場所は
 * 実行ファイルのディレクトリからの道筋で書く。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExA(LPCSTR name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, void *security, DWORD create, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define MARK 1234u
#define ALTERED 0x8u
#define DLL_DIR 0x100u
#define APPLICATION_DIR 0x200u
#define USER_DIRS 0x400u
#define SYSTEM32 0x800u
#define DEFAULT_DIRS 0x1000u
#define INVALID ((HANDLE)(__INTPTR_TYPE__)-1)

#ifdef _WIN64
#define TOP "x64plug.dll"
#else
#define TOP "plugtop.dll"
#endif

static char dir[300];
static DWORD dir_len;
static char full[400];
static unsigned short wide[400];
static char path[400];

/* 実行ファイルのディレクトリの下の `tail` の完全な名前。 */
static const char *under(const char *tail) {
    DWORD i;
    for (i = 0; i < dir_len; i++) {
        full[i] = dir[i];
    }
    for (i = 0; tail[i] != 0; i++) {
        full[dir_len + i] = tail[i];
    }
    full[dir_len + i] = 0;
    return full;
}

/* 資源 `id` の DLL を `tail` へ書き出す。 */
static void written(DWORD id, const char *tail) {
    HANDLE info = FindResourceA(NULL, (LPCSTR)(__UINTPTR_TYPE__)id, (LPCSTR)10);
    DWORD size = SizeofResource(NULL, info);
    DWORD done = 0;
    HANDLE file = CreateFileA(under(tail), 0x40000000u, 0, NULL, 2, 0x80, NULL);
    if (file == INVALID || !WriteFile(file, LockResource(LoadResource(NULL, info)), size, &done, NULL) || done != size) {
        put("write failed\r\n");
    }
    CloseHandle(file);
}

/* 読み込んでいれば、実行ファイルのディレクトリからの道筋を書く。 */
static void where(const char *name) {
    HANDLE module = GetModuleHandleA(name);
    DWORD got;
    if (module == NULL) {
        return;
    }
    got = GetModuleFileNameA(module, path, sizeof path);
    put("    ");
    put(got > dir_len ? path + dir_len : path);
    put("\r\n");
}

static void finish(const char *label, HANDLE got) {
    DWORD error = GetLastError();
    put("  ");
    put(label);
    put(got != NULL ? " loaded" : " null");
    put(" error=");
    put_hex(error);
    put("\r\n");
    where(TOP);
#ifndef _WIN64
    where("plugbase.dll");
#endif
    if (got != NULL) {
        FreeLibrary(got);
        if (GetModuleHandleA(TOP) != NULL) {
            put("    still loaded\r\n");
        }
    }
}

/* 名前 `name` をそのまま UTF-16 にして旗 `flags` で読み込む。 */
static void load_name(const char *label, const char *name, DWORD flags) {
    DWORD i;
    HANDLE got;
    for (i = 0; i <= length(name); i++) {
        wide[i] = (unsigned short)name[i];
    }
    SetLastError(MARK);
    got = LoadLibraryExW(wide, NULL, flags);
    finish(label, got);
}

static void load(const char *label, const char *tail, DWORD flags) {
    load_name(label, under(tail), flags);
}

static void each(const char *tail) {
    load("0", tail, 0);
    load("8", tail, ALTERED);
    load("100", tail, DLL_DIR);
    load("200", tail, APPLICATION_DIR);
    load("400", tail, USER_DIRS);
    load("800", tail, SYSTEM32);
    load("1000", tail, DEFAULT_DIRS);
    load("1100", tail, DLL_DIR | DEFAULT_DIRS);
    load("300", tail, DLL_DIR | APPLICATION_DIR);
    load("900", tail, DLL_DIR | SYSTEM32);
}

void entry(void) {
    HANDLE got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dir_len = GetModuleFileNameA(NULL, dir, sizeof dir);
    while (dir_len > 0 && dir[dir_len - 1] != '\\') {
        dir_len--;
    }
    dir[dir_len] = 0;
    SetCurrentDirectoryA(dir);
    CreateDirectoryA("sub", NULL);
    CreateDirectoryA("lone", NULL);
    CreateDirectoryA("cwd", NULL);

#ifdef _WIN64
    written(1, "sub\\x64plug.dll");
    put("alone:\r\n");
    each("sub\\x64plug.dll");
#else
    written(1, "sub\\plugbase.dll");
    written(2, "sub\\plugtop.dll");
    written(2, "lone\\plugtop.dll");
    written(1, "cwd\\plugbase.dll");
    put("beside:\r\n");
    each("sub\\plugtop.dll");
    put("missing dependency:\r\n");
    each("lone\\plugtop.dll");
    put("current directory:\r\n");
    SetCurrentDirectoryA("cwd");
    load("0", "lone\\plugtop.dll", 0);
    load("8", "lone\\plugtop.dll", ALTERED);
    load("1100", "lone\\plugtop.dll", DLL_DIR | DEFAULT_DIRS);
    SetCurrentDirectoryA(dir);
    written(1, "plugbase.dll");
    put("application directory:\r\n");
    each("sub\\plugtop.dll");
    each("lone\\plugtop.dll");
#endif

    put("refused:\r\n");
    load("108", "sub\\" TOP, DLL_DIR | ALTERED);
    load("1008", "sub\\" TOP, DEFAULT_DIRS | ALTERED);
    load("missing 1100", "sub\\none.dll", DLL_DIR | DEFAULT_DIRS);
    load("no directory 1100", "none\\" TOP, DLL_DIR | DEFAULT_DIRS);
    load_name("relative 100", "sub\\" TOP, DLL_DIR);
    load_name("relative 1000", "sub\\" TOP, DEFAULT_DIRS);
    load_name("relative 1100", "sub\\" TOP, DLL_DIR | DEFAULT_DIRS);
    load_name("name 100", TOP, DLL_DIR);

#ifndef _WIN64
    put("combined flags:\r\n");
    load("108 no imports", "sub\\plugbase.dll", DLL_DIR | ALTERED);
    load("1008 no imports", "sub\\plugbase.dll", DEFAULT_DIRS | ALTERED);
    load("108 missing", "sub\\none.dll", DLL_DIR | ALTERED);
    load_name("relative 108", "sub\\plugbase.dll", DLL_DIR | ALTERED);
    load_name("relative 1008", "sub\\plugbase.dll", DEFAULT_DIRS | ALTERED);
    got = LoadLibraryExA(under("sub\\plugbase.dll"), NULL, 0);
    load("108 dependency loaded", "sub\\plugtop.dll", DLL_DIR | ALTERED);
    FreeLibrary(got);
    got = LoadLibraryExA(under("sub\\plugtop.dll"), NULL, 0);
    load("108 already loaded", "sub\\plugtop.dll", DLL_DIR | ALTERED);
    FreeLibrary(got);
#endif

    put("ansi:\r\n");
    SetLastError(MARK);
    got = LoadLibraryExA(under("sub\\" TOP), NULL, DLL_DIR | DEFAULT_DIRS);
    finish("1100", got);
    ExitProcess(42);
}
