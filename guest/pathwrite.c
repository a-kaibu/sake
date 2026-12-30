/*
 * 書く前の道筋の用意の縦断シナリオ (shell32 の SHPathPrepareForWriteA)。体験版 c02c の Inno Setup は、入れ先のフォルダを決めた後で
 * SHPathPrepareForWriteA (0, 0, 道筋, 0) を呼び、ネットワークのドライブか取り出せる媒体なら使えるようにさせる。固定のドライブだけを測る。
 *
 * 各行の前に最後のエラーを 0x1234 にする。無い道筋の最後のエラーは、同じ Windows でも機械と実行によって ERROR_PATH_NOT_FOUND (3) か
 * ERROR_MORE_DATA (0xEA) になる (CI の windows-2025 はどの行も両方を返した) ので、二つは 3 と書く。
 */
#include "out.h"

IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR path);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234
#define HRESULT_PATH_NOT_FOUND 0x80070003u
#define PATH_NOT_FOUND 3u
#define MORE_DATA 234u

static void prepare(const char *name, LPCSTR path) {
    DWORD error;
    DWORD result;
    SetLastError(MARK);
    result = (DWORD)SHPathPrepareForWriteA(NULL, NULL, path, 0);
    error = GetLastError();
    if (result == HRESULT_PATH_NOT_FOUND && error == MORE_DATA) {
        error = PATH_NOT_FOUND;
    }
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
