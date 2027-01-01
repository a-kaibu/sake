/*
 * DLL や実行ファイルをデータとして読み込む LoadLibraryExW (LOAD_LIBRARY_AS_DATAFILE と
 * LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE) を確かめるゲスト。Notepad++ は plugins\Config\nppPluginList.dll を
 * こう読み込んで資源を引く。
 *
 * 資源の DLL (guest/datares.c) を data.bin へ書き出し、旗ごとに読み込んで、ハンドルの下の位、名前での引き方、資源の
 * 場所と中身、開いたままの書き込みと削除、放した後を書く。アドレスは書かず、ハンドルからの差だけを書く。
 */
#include "out.h"

typedef const unsigned short *LPCWSTR;

IMPORT HANDLE WINAPI LoadLibraryExW(LPCWSTR name, HANDLE file, DWORD flags);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT DWORD WINAPI GetModuleFileNameW(HANDLE module, unsigned short *name, DWORD size);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT BOOL WINAPI DeleteFileW(LPCWSTR name);
IMPORT DWORD WINAPI GetFullPathNameW(LPCWSTR name, DWORD size, unsigned short *full, unsigned short **part);
IMPORT HANDLE WINAPI CreateFileW(LPCWSTR name, DWORD access, DWORD share, void *security, DWORD create, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT HANDLE WINAPI FindResourceW(HANDLE module, LPCWSTR name, LPCWSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);

#define MARK 1234u
#define DATAFILE 0x2u
#define EXCLUSIVE 0x40u
#define ID(n) ((LPCWSTR)(__UINTPTR_TYPE__)(n))
#define INVALID ((HANDLE)(__INTPTR_TYPE__)-1)

static unsigned short copy[300];

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put("  ");
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* 資源に持つ DLL を data.bin へ書き出す。 */
static BOOL written(void) {
    HANDLE info = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    DWORD size = SizeofResource(NULL, info);
    DWORD done = 0;
    HANDLE got = CreateFileW(copy, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    BOOL ok = got != INVALID && WriteFile(got, LockResource(LoadResource(NULL, info)), size, &done, NULL) && done == size;
    CloseHandle(got);
    return ok;
}

static void opens(const char *name, DWORD access, DWORD share) {
    HANDLE got = CreateFileW(copy, access, share, NULL, 3, 0x80, NULL);
    value(name, got != INVALID);
    if (got != INVALID) {
        CloseHandle(got);
    }
    SetLastError(MARK);
}

static void look(HANDLE module) {
    const unsigned char *base = (const unsigned char *)((__UINTPTR_TYPE__)module & ~(__UINTPTR_TYPE__)3);
    HANDLE info, data;
    const char *bytes;
    unsigned short name[300];
    SetLastError(MARK);
    value("low", (DWORD)((__UINTPTR_TYPE__)module & 0xffff));
    value("magic", base[0] | (base[1] << 8));
    value("by_name", GetModuleHandleW(copy) != NULL);
    value("by_file", GetModuleHandleW(L"data.bin") != NULL);
    value("file_name", GetModuleFileNameW(module, name, 300));
    info = FindResourceW(module, ID(7), L"TEXTINCLUDE");
    value("found", info != NULL);
    if (info != NULL) {
        value("size", SizeofResource(module, info));
        data = LoadResource(module, info);
        bytes = LockResource(data);
        value("offset", (DWORD)((const unsigned char *)bytes - base));
        put("  text=");
        put(bytes);
        put("\r\n");
        SetLastError(MARK);
    }
    value("missing_name", FindResourceW(module, ID(8), L"TEXTINCLUDE") != NULL);
    value("missing_type", FindResourceW(module, ID(7), L"NOSUCHTYPE") != NULL);
    opens("read_open", 0x80000000u, 1);
    opens("write_open", 0x40000000u, 3);
    opens("read_all_share", 0x80000000u, 7);
    /* 読み込んだままの作り直し (CREATE_ALWAYS)。 */
    {
        HANDLE got = CreateFileW(copy, 0x40000000u, 7, NULL, 2, 0x80, NULL);
        value("truncate", got != INVALID);
        if (got != INVALID) {
            CloseHandle(got);
        }
        SetLastError(MARK);
    }
}

static void with_flags(const char *name, DWORD flags) {
    HANDLE first, second;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    value("written", written());
    first = LoadLibraryExW(copy, NULL, flags);
    value("loaded", first != NULL);
    if (first == NULL) {
        return;
    }
    look(first);
    second = LoadLibraryExW(copy, NULL, flags);
    value("again_same", second == first);
    value("again_low", (DWORD)((__UINTPTR_TYPE__)second & 0xffff));
    value("freed_second", FreeLibrary(second));
    value("freed_first", FreeLibrary(first));
    value("freed_more", FreeLibrary(first));
    opens("write_after", 0x40000000u, 3);
    /* 読み込んだままの削除は、消した後の開き直しと放し方まで見る。 */
    SetLastError(MARK);
    first = LoadLibraryExW(copy, NULL, flags);
    value("reloaded", first != NULL);
    value("delete_while", DeleteFileW(copy));
    value("size_after", FindResourceW(first, ID(7), L"TEXTINCLUDE") != NULL);
    value("load_after", LoadLibraryExW(copy, NULL, flags) != NULL);
    value("freed_deleted", FreeLibrary(first));
}

void entry(void) {
    static unsigned short missing[300];
    unsigned short *part;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("datafile: start\r\n");
    GetFullPathNameW(L"data.bin", 300, copy, &part);
    GetFullPathNameW(L"nothing.bin", 300, missing, &part);
    SetLastError(MARK);
    with_flags("datafile", DATAFILE);
    with_flags("exclusive", EXCLUSIVE);
    put("absent:\r\n");
    SetLastError(MARK);
    value("loaded", LoadLibraryExW(missing, NULL, EXCLUSIVE) != NULL);
    value("deleted", DeleteFileW(copy));
    put("datafile: end\r\n");
    ExitProcess(42);
}
