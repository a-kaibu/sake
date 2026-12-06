/*
 * セキュリティ属性つきの CreateFileA の縦断シナリオ。NScripter の体験版の CRT (MSVC6 の _sopen) は fopen で
 * SECURITY_ATTRIBUTES (nLength 12、lpSecurityDescriptor NULL、bInheritHandle は _O_NOINHERIT でなければ 1) を渡す。
 *
 * - NULL の属性で作ったファイルを、属性 {12,NULL,1}・{12,NULL,0}・{0,NULL,1}・{100,NULL,0} で開く。
 * - 無いファイルを {12,NULL,1} で開く。属性 {12,NULL,1} で新しく作る。
 * 開けたか (INVALID_HANDLE_VALUE でないか) と最後のエラーを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI DeleteFileA(const char *name);

#define MARK 1234u
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define OPEN_EXISTING 3u
#define NORMAL 0x80u

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} Security;

static void open_with(const char *name, const char *file, DWORD length, BOOL inherit, DWORD access, DWORD how) {
    Security security;
    HANDLE handle;
    security.length = length;
    security.descriptor = NULL;
    security.inherit = inherit;
    SetLastError(MARK);
    handle = CreateFileA(file, access, 3, &security, how, NORMAL, NULL);
    put(name);
    put(" opened=");
    put_hex(handle != INVALID_HANDLE_VALUE);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (handle != INVALID_HANDLE_VALUE) {
        CloseHandle(handle);
    }
}

void entry(void) {
    HANDLE made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("filesec: start\r\n");
    made = CreateFileA("filesec.tmp", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, NORMAL, NULL);
    CloseHandle(made);
    open_with("inherit", "filesec.tmp", 12, 1, GENERIC_READ, OPEN_EXISTING);
    open_with("plain", "filesec.tmp", 12, 0, GENERIC_READ, OPEN_EXISTING);
    open_with("length0", "filesec.tmp", 0, 1, GENERIC_READ, OPEN_EXISTING);
    open_with("length100", "filesec.tmp", 100, 0, GENERIC_READ, OPEN_EXISTING);
    open_with("missing", "filesec.missing", 12, 1, GENERIC_READ, OPEN_EXISTING);
    open_with("create", "filesec2.tmp", 12, 1, GENERIC_WRITE, CREATE_ALWAYS);
    DeleteFileA("filesec.tmp");
    DeleteFileA("filesec2.tmp");
    put("filesec: end\r\n");
    ExitProcess(42);
}
