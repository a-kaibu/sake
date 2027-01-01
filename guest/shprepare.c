/*
 * SHPathPrepareForWriteA の旗と持ち主の答え。
 *
 * C: の根に spw.d を作り、在る・無い・ファイルの道筋を旗ごとに渡す。戻り値、呼んだ後に在る名前、最後のエラーを書く
 * (呼ぶ前は 0x1234、無い道筋の 3 と 0xEA と 0x12A は機械と実行で変わるので 3 と書く)。持ち主は自分の窓で、持ち主の
 * ある呼び出しの最後のエラーは実行ごとに違うので書かない。
 */
#include "out.h"

#include "user.h"

IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR path);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234
#define MORE_DATA 234u

static const char *const WATCHED[] = {"deep\\sub\\f.txt", "deep\\sub", "deep", "one", "f.txt", "f.txt\\x", "name.ext", "rel"};

static void clean(void) {
    RemoveDirectoryA("C:\\spw-none");
    DWORD i;
    for (i = 0; i < sizeof WATCHED / sizeof *WATCHED; i++) {
        DeleteFileA(WATCHED[i]);
        RemoveDirectoryA(WATCHED[i]);
    }
}

static void prepare(const char *name, HANDLE owner, LPCSTR path, DWORD flags) {
    DWORD done;
    DWORD result;
    DWORD error;
    DWORD i;
    HANDLE file;
    clean();
    file = CreateFileA("f.txt", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(file, "x", 1, &done, NULL);
    CloseHandle(file);
    SetLastError(MARK);
    result = (DWORD)SHPathPrepareForWriteA(owner, NULL, path, flags);
    error = GetLastError();
    put(name);
    put(" flags=");
    put_hex(flags);
    put("=");
    put_hex(result);
    if (owner == NULL) {
        put(" error=");
        put_hex(result != 0 && (error == MORE_DATA || error == 0x12Au) ? 3u : error);
    }
    put(" left=");
    for (i = 0; i < sizeof WATCHED / sizeof *WATCHED; i++) {
        if (GetFileAttributesA(WATCHED[i]) != 0xFFFFFFFFu) {
            put("[");
            put(WATCHED[i]);
            put("]");
        }
    }
    put("\r\n");
}

static const DWORD FLAGS[] = {0, 1, 4, 5, 8, 9};

static const struct {
    const char *name;
    const char *path;
} PATHS[] = {
    {"existing", "C:\\spw.d"},
    {"leaf", "C:\\spw.d\\one"},
    {"deep", "C:\\spw.d\\deep\\sub"},
    {"slash", "C:\\spw.d\\one\\"},
    {"file", "C:\\spw.d\\f.txt"},
    {"under file", "C:\\spw.d\\f.txt\\x"},
    {"name", "C:\\spw.d\\deep\\sub\\f.txt"},
    {"ext", "C:\\spw.d\\name.ext"},
    {"relative", "rel"},
    {"invalid", "C:\\spw.d\\a<b"},
    {"empty", ""},
    {"drive root", "C:\\"},
    {"under root", "C:\\spw-none"},
};

void entry(void) {
    HANDLE window;
    DWORD i;
    DWORD j;
    WNDCLASSA class = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shprepare: start\r\n");
    class.proc = DefWindowProcA;
    class.class_name = "SakePrepare";
    RegisterClassA(&class);
    window = CreateWindowExA(0, "SakePrepare", "", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    SetCurrentDirectoryA("C:\\");
    CreateDirectoryA("spw.d", NULL);
    SetCurrentDirectoryA("spw.d");
    for (i = 0; i < sizeof PATHS / sizeof *PATHS; i++) {
        for (j = 0; j < sizeof FLAGS / sizeof *FLAGS; j++) {
            prepare(PATHS[i].name, NULL, PATHS[i].path, FLAGS[j]);
        }
    }
    prepare("owner existing", window, "C:\\spw.d", 0);
    prepare("owner missing", window, "C:\\spw.d\\one", 0);
    prepare("owner create", window, "C:\\spw.d\\deep\\sub", 1);
    clean();
    SetCurrentDirectoryA("C:\\");
    RemoveDirectoryA("spw.d");
    put("shprepare: done\r\n");
    ExitProcess(42);
}
