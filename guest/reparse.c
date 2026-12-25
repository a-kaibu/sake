/*
 * 再解析点を追わずに開く旗 (rg.exe はファイルの種類を FILE_FLAG_OPEN_REPARSE_POINT と FILE_FLAG_BACKUP_SEMANTICS で開いて
 * 調べる) と、標準出力の GetFileInformationByHandle。
 *
 * 一行は、呼び出しの名、答え、最後のエラー (呼ぶ前は MARK)、ファイルなら属性と長さと名前の数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI GetFileInformationByHandle(HANDLE file, DWORD *info);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

#define MARK 1234u
/* FILE_FLAG_OPEN_REPARSE_POINT と FILE_FLAG_BACKUP_SEMANTICS。 */
#define NO_FOLLOW 0x02200000u

static void describe(const char *what, HANDLE file, int sized) {
    DWORD info[13] = {0};
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = GetFileInformationByHandle(file, info);
    error = GetLastError();
    put(what);
    put(": info=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" attributes=");
    put_hex(info[0]);
    put(" links=");
    put_hex(info[10]);
    if (sized) {
        put(" size=");
        put_hex(info[9]);
    }
    put("\r\n");
}

static void open(const char *what, const char *name, DWORD access, DWORD disposition, int sized) {
    HANDLE file;
    DWORD error;
    SetLastError(MARK);
    file = CreateFileA(name, access, 3, NULL, disposition, NO_FOLLOW, NULL);
    error = GetLastError();
    put(what);
    put(": open=");
    put_hex(file != INVALID_HANDLE_VALUE);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (file != INVALID_HANDLE_VALUE) {
        describe(what, file, sized);
        CloseHandle(file);
    }
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    CreateDirectoryA("rp.dir", NULL);
    open("create", "rp.dir\\a.txt", 0x40000000u, 1, 1);
    open("read", "rp.dir\\a.txt", 0x80000000u, 3, 1);
    open("query", "rp.dir\\a.txt", 0, 3, 1);
    open("missing", "rp.dir\\b.txt", 0, 3, 1);
    /* 受け取り側がファイルかパイプかで属性は違うので、答えられることだけを見る。 */
    {
        DWORD info[13];
        put("stdout: info=");
        put_hex((DWORD)GetFileInformationByHandle(out, info));
        put("\r\n");
    }
    DeleteFileA("rp.dir\\a.txt");
    RemoveDirectoryA("rp.dir");
    put("reparse: end\r\n");
    ExitProcess(42);
}
