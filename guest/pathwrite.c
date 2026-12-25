/*
 * 書く前の道筋の用意の縦断シナリオ (shell32 の SHPathPrepareForWriteA)。体験版 c02c の Inno Setup は、入れ先のフォルダを決めた後で
 * SHPathPrepareForWriteA (0, 0, 道筋, 0) を呼び、ネットワークのドライブか取り出せる媒体なら使えるようにさせる。固定のドライブだけを測る。
 *
 * 各行の前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR path);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static void prepare(const char *name, LPCSTR path) {
    DWORD error;
    DWORD result;
    SetLastError(MARK);
    result = (DWORD)SHPathPrepareForWriteA(NULL, NULL, path, 0);
    error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put(" exists=");
    put_hex(GetFileAttributesA(path) != 0xFFFFFFFFu);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathwrite: start\r\n");
    prepare("missing", "C:\\sake-missing\\sub");
    prepare("missing.again", "C:\\sake-missing\\sub");
    prepare("missing.slash", "C:\\sake-missing\\");
    prepare("missing.one", "C:\\sake-missing");
    prepare("root", "C:\\");
    prepare("windows", "C:\\Windows");
    prepare("windows.slash", "C:\\Windows\\");
    prepare("lower", "c:\\windows\\sake-missing");
    put("pathwrite: end\r\n");
    ExitProcess(42);
}
