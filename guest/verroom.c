/*
 * GetFileVersionInfoA・GetFileVersionInfoW に、資源の大きさと違う入れ物を渡したときの縦断シナリオ (version.dll)。資源は
 * guest/verroom.rc。
 *
 * 自分の実行ファイルの版の情報の大きさ full を問い、資源の長さを len = (full - 4) / 2 とする。入れ物を 0xCC で埋め、いろいろな大きさで
 * 呼んで、答え、最後のエラー、書いた範囲の終わり、len の位置の 4 バイト、len + 4 より後ろに書いたバイトの和を書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(const char *name, DWORD *handle);
IMPORT DWORD WINAPI GetFileVersionInfoSizeW(const WCHAR *name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(const char *name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI GetFileVersionInfoW(const WCHAR *name, DWORD handle, DWORD size, void *data);

#define MARK 1234u
#define ROOM 8192u

static unsigned char block[ROOM];
static char path[260];
static WCHAR wide[260];
static DWORD full;

static void ask(const char *label, DWORD size, BOOL unicode) {
    DWORD len = (full - 4) / 2;
    DWORD i, error, end = 0, sum = 0;
    BOOL ok;
    for (i = 0; i < ROOM; i++) {
        block[i] = 0xCC;
    }
    SetLastError(MARK);
    ok = unicode ? GetFileVersionInfoW(wide, 0, size, block) : GetFileVersionInfoA(path, 0, size, block);
    error = GetLastError();
    for (i = 0; i < ROOM; i++) {
        if (block[i] != 0xCC) {
            end = i + 1;
        }
    }
    for (i = len + 4; i < end; i++) {
        sum += block[i];
    }
    put(label);
    put(unicode ? ".w=" : ".a=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put(" end=");
    put_hex(end);
    put(" mark=");
    put_hex(block[len] | (DWORD)block[len + 1] << 8 | (DWORD)block[len + 2] << 16 | (DWORD)block[len + 3] << 24);
    put(" sum=");
    put_hex(sum);
    put("\r\n");
}

static void sizes(BOOL unicode) {
    DWORD len = (full - 4) / 2;
    ask("len", len, unicode);
    ask("len_1", len + 1, unicode);
    ask("len_2", len + 2, unicode);
    ask("len_4", len + 4, unicode);
    ask("len_5", len + 5, unicode);
    ask("less", full - 1, unicode);
    ask("full", full, unicode);
    ask("more", full + 1, unicode);
    ask("much", full + 100, unicode);
    ask("page", 4096, unicode);
}

void entry(void) {
    DWORD handle, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verroom: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    for (i = 0; path[i] != 0; i++) {
        wide[i] = (WCHAR)(unsigned char)path[i];
    }
    full = GetFileVersionInfoSizeA(path, &handle);
    put("size.a=");
    put_hex(full);
    put(" size.w=");
    put_hex(GetFileVersionInfoSizeW(wide, &handle));
    put("\r\n");
    sizes(FALSE);
    sizes(TRUE);
    put("verroom: exit\r\n");
    ExitProcess(42);
}
