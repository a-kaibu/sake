/*
 * `\\?\` で始まる名前 (rg.exe は検索するファイルをこの形で開く)。正規化で変わらない名前だけ。
 *
 * 一行は、呼び出しの名、答え、最後のエラー (呼ぶ前は MARK)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI GetFullPathNameW(const WCHAR *name, DWORD size, WCHAR *out_name, WCHAR **part);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT DWORD WINAPI GetFileAttributesW(const WCHAR *name);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryW(const WCHAR *name);
IMPORT BOOL WINAPI DeleteFileW(const WCHAR *name);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define MARK 1234u

static WCHAR full[600];

/* `\\?\` と現在のディレクトリと `name` をつないだ名前。 */
static const WCHAR *verbatim(const char *name) {
    static WCHAR relative[64];
    DWORD i;
    for (i = 0; name[i] != 0; i++) relative[i] = (WCHAR)name[i];
    relative[i] = 0;
    full[0] = '\\';
    full[1] = '\\';
    full[2] = '?';
    full[3] = '\\';
    GetFullPathNameW(relative, 500, full + 4, NULL);
    return full;
}

static void show(const char *what, DWORD value) {
    DWORD error = GetLastError();
    put(what);
    put(": ");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void open(const char *what, const WCHAR *name, DWORD disposition) {
    HANDLE file;
    SetLastError(MARK);
    file = CreateFileW(name, 0xC0000000u, 3, NULL, disposition, 0, NULL);
    show(what, file != INVALID_HANDLE_VALUE);
    if (file != INVALID_HANDLE_VALUE) CloseHandle(file);
}

static void attributes(const char *what, const char *name) {
    const WCHAR *path = verbatim(name);
    SetLastError(MARK);
    show(what, GetFileAttributesW(path));
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    SetLastError(MARK);
    show("mkdir", CreateDirectoryW(verbatim("vb.dir"), NULL));
    open("create", verbatim("vb.dir\\a.txt"), 1);
    open("open", verbatim("vb.dir\\a.txt"), 3);
    open("missing.file", verbatim("vb.dir\\b.txt"), 3);
    open("missing.folder", verbatim("vb.none\\a.txt"), 3);
    attributes("file", "vb.dir\\a.txt");
    attributes("folder", "vb.dir");
    attributes("folder.slash", "vb.dir\\");
    attributes("file.case", "VB.DIR\\A.TXT");
    SetLastError(MARK);
    show("delete", DeleteFileW(verbatim("vb.dir\\a.txt")));
    SetLastError(MARK);
    show("rmdir", RemoveDirectoryW(verbatim("vb.dir")));
    put("verbatim: end\r\n");
    ExitProcess(42);
}
