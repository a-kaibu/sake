/*
 * 完全な名前で指した DLL を後から読み込む縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary と DllMain)。体験版 c02c の
 * Inno Setup の子は、一時のディレクトリに書き出した _shfoldr.dll を完全な名前で読み込む。
 *
 * 自分の実行ファイルを読み、DLL の印を立てて入口を dll_main に変えた写しを、隣の新しいディレクトリ loadpath.dir へ書いて
 * 読み込む。DLL は望む基底が実行ファイルと同じなので再配置される。写しの DllMain は、理由・三つ目の引数が NULL か・
 * 渡された基底が自分のイメージか・入ったときの最後のエラーを書き、最後のエラーを 77 にして戻る。
 * 名前に fail のある写しは DLL_PROCESS_ATTACH で FALSE を返す。
 *
 * ハンドルとアドレスは実行のたびに変わるので、NULL かどうかと等しいかどうかを書く。各行の前に最後のエラーを 1234 にし、
 * 関数の結果と最後のエラーを書く。最後は読み込んだまま ExitProcess で終わる。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, LPVOID security);

#define MARK 1234u
#define MOST 65536u

extern unsigned char __ImageBase;

static unsigned char image[MOST];
static char base[300];
static DWORD base_length;
static char path[300];

__declspec(dllexport) DWORD WINAPI marker(DWORD value) {
    return value + 0x51u;
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static BOOL has_fail(const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        if (text[i] == 'f' && text[i + 1] == 'a' && text[i + 2] == 'i' && text[i + 3] == 'l') {
            return TRUE;
        }
    }
    return FALSE;
}

static BOOL WINAPI dll_main(HANDLE instance, DWORD reason, LPVOID reserved) {
    DWORD error = GetLastError();
    char name[300];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("  dll reason=");
    put_hex(reason);
    put(" reserved=");
    put_hex(reserved != NULL);
    put(" own=");
    put_hex((unsigned char *)instance == &__ImageBase);
    put(" error=");
    put_hex(error);
    put("\r\n");
    name[0] = 0;
    GetModuleFileNameA(instance, name, sizeof name);
    SetLastError(77);
    return reason != 1 || !has_fail(name);
}

static const char *full(const char *tail) {
    DWORD i;
    for (i = 0; i < base_length; i++) {
        path[i] = base[i];
    }
    for (i = 0; tail[i] != 0; i++) {
        path[base_length + i] = tail[i];
    }
    path[base_length + i] = 0;
    return path;
}

static void save(const char *tail, const unsigned char *bytes, DWORD size) {
    DWORD wrote = 0;
    HANDLE file = CreateFileA(full(tail), GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    if (size != 0) {
        WriteFile(file, bytes, size, &wrote, NULL);
    }
    CloseHandle(file);
}

static HANDLE load(const char *label, const char *name, HANDLE expected) {
    HANDLE module;
    SetLastError(MARK);
    module = LoadLibraryA(name);
    result(label, expected == NULL ? module != NULL : module == expected);
    return module;
}

static void find(const char *label, const char *name, HANDLE expected) {
    SetLastError(MARK);
    result(label, expected == NULL ? GetModuleHandleA(name) != NULL : GetModuleHandleA(name) == expected);
}

static BOOL same_text(const char *a, const char *b) {
    DWORD i;
    for (i = 0; a[i] != 0 && a[i] == b[i]; i++) {
    }
    return a[i] == b[i];
}

static DWORD WINAPI idle(LPVOID argument) {
    (void)argument;
    put("  thread\r\n");
    return 5;
}

void entry(void) {
    static const unsigned char text[] = "This is a plain text file, not an executable. It is longer than sixty-four bytes.\r\n";
    typedef DWORD(WINAPI * marker_function)(DWORD);
    char name[300];
    DWORD got = 0, i, header, thread_id;
    HANDLE file, module, thread;
    void *found;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadpath: start\r\n");
    GetModuleFileNameA(NULL, base, sizeof base);
    file = CreateFileA(base, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, image, MOST, &got, NULL);
    CloseHandle(file);
    for (i = 0; base[i] != 0; i++) {
        if (base[i] == '\\') {
            base_length = i + 1;
        }
    }
    CreateDirectoryA(full("loadpath.dir"), NULL);

    load("absent", full("loadpath.dir\\sakeabsent.dll"), NULL);
    load("nodir", full("loadpath.none\\sakeabsent.dll"), NULL);
    save("loadpath.dir\\sakeempty.dll", text, 0);
    load("empty", full("loadpath.dir\\sakeempty.dll"), NULL);
    DeleteFileA(full("loadpath.dir\\sakeempty.dll"));
    save("loadpath.dir\\saketext.dll", text, sizeof text - 1);
    load("text", full("loadpath.dir\\saketext.dll"), NULL);
    DeleteFileA(full("loadpath.dir\\saketext.dll"));
    save("loadpath.dir\\sakemz.dll", image, 2);
    load("mz", full("loadpath.dir\\sakemz.dll"), NULL);
    DeleteFileA(full("loadpath.dir\\sakemz.dll"));

    header = (DWORD)image[60] | (DWORD)image[61] << 8;
    /* IMAGE_FILE_HEADER の Characteristics に IMAGE_FILE_DLL (0x2000) を立て、AddressOfEntryPoint を dll_main にする。 */
    image[header + 23] |= 0x20;
    i = (DWORD)((unsigned char *)dll_main - &__ImageBase);
    image[header + 40] = (unsigned char)i;
    image[header + 41] = (unsigned char)(i >> 8);
    image[header + 42] = (unsigned char)(i >> 16);
    image[header + 43] = (unsigned char)(i >> 24);
    save("loadpath.dir\\sakemod.dll", image, got);
    module = load("load", full("loadpath.dir\\sakemod.dll"), NULL);
    result("load.moved", (unsigned char *)module != &__ImageBase);
    load("again", full("loadpath.dir\\sakemod.dll"), module);
    load("case", full("LOADPATH.DIR\\SakeMod.DLL"), module);
    load("bare_extension", full("loadpath.dir\\sakemod"), module);
    load("name", "sakemod.dll", module);
    find("handle.name", "sakemod.dll", module);
    find("handle.no_extension", "SAKEMOD", module);
    find("handle.full", full("loadpath.dir\\sakemod.dll"), module);
    find("handle.other_directory", full("sakemod.dll"), NULL);
    SetLastError(MARK);
    i = GetModuleFileNameA(module, name, sizeof name);
    result("path", same_text(name, full("loadpath.dir\\sakemod.dll")));
    SetLastError(MARK);
    found = GetProcAddress(module, "_marker@4");
    result("proc", found != NULL);
    result("proc.call", found != NULL ? ((marker_function)found)(0x100) : 0);
    result("proc.moved", found != (void *)marker);
    SetLastError(MARK);
    result("proc.missing", GetProcAddress(module, "sake_no_such_export") != NULL);

    thread = CreateThread(NULL, 0, idle, NULL, 0, &thread_id);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);

    for (i = 0; i < 4; i++) {
        SetLastError(MARK);
        result("free", (DWORD)FreeLibrary(module));
    }
    find("handle.once", "sakemod.dll", module);
    SetLastError(MARK);
    result("free.last", (DWORD)FreeLibrary(module));
    find("handle.freed", "sakemod.dll", NULL);
    SetLastError(MARK);
    result("free.stale", (DWORD)FreeLibrary(module));
    thread = CreateThread(NULL, 0, idle, NULL, 0, &thread_id);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);

    save("loadpath.dir\\sakefail.dll", image, got);
    load("refused", full("loadpath.dir\\sakefail.dll"), NULL);
    find("handle.refused", "sakefail.dll", NULL);
    result("refused.deleted", (DWORD)DeleteFileA(full("loadpath.dir\\sakefail.dll")));

    load("load.again", full("loadpath.dir\\sakemod.dll"), NULL);
    put("loadpath: exit\r\n");
    ExitProcess(42);
}
