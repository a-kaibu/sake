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
IMPORT BOOL WINAPI VerQueryValueA(const void *block, const char *sub, void **value, DWORD *size);
IMPORT BOOL WINAPI VerQueryValueW(const void *block, const WCHAR *sub, void **value, DWORD *size);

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

static void query(const char *label, const char *sub) {
    unsigned char *value = block;
    DWORD length = 0x5A5A5A5Au, error, i;
    WCHAR name[64];
    BOOL ok;
    int unicode;
    for (i = 0; sub[i] != 0; i++) {
        name[i] = (WCHAR)sub[i];
    }
    name[i] = 0;
    for (unicode = 0; unicode < 2; unicode++) {
        value = block;
        length = 0x5A5A5A5Au;
        SetLastError(MARK);
        ok = unicode ? VerQueryValueW(block, name, (void **)&value, &length) : VerQueryValueA(block, sub, (void **)&value, &length);
        error = GetLastError();
        put(label);
        put(unicode ? ".w " : ".a ");
        put(sub);
        put(" ok=");
        put_hex((DWORD)ok);
        put(" error=");
        put_hex(error);
        put(" at=");
        put_hex((DWORD)(value - block));
        put(" len=");
        put_hex(length);
        if (ok && length != 0 && length != 0x5A5A5A5Au) {
            put(" first=");
            put_hex(value[0] | (DWORD)value[1] << 8 | (DWORD)value[2] << 16 | (DWORD)value[3] << 24);
        }
        put("\r\n");
    }
}

static void queries(const char *label, DWORD size) {
    DWORD i, error;
    BOOL ok;
    for (i = 0; i < ROOM; i++) {
        block[i] = 0xCC;
    }
    SetLastError(MARK);
    ok = GetFileVersionInfoA(path, 0, size, block);
    error = GetLastError();
    put(label);
    put(" got=");
    put_hex((DWORD)ok);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (size >= 92) {
        query(label, "\\");
        query(label, "\\VarFileInfo\\Translation");
        query(label, "\\StringFileInfo\\041104B0\\FileVersion");
        query(label, "\\StringFileInfo\\041104B0\\ProductName");
    }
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
    ask("w91", 91, TRUE);
    ask("w92", 92, TRUE);
    ask("w95", 95, TRUE);
    ask("w96", 96, TRUE);
    ask("w200", 200, TRUE);
    queries("s0", 0);
    queries("s1", 1);
    queries("s65", 65);
    queries("s91", 91);
    queries("s92", 92);
    queries("s95", 95);
    queries("s96", 96);
    queries("s200", 200);
    queries("s400", 400);
    queries("s420", 420);
    queries("s440", 440);
    queries("s470", 470);
    queries("s484", 484);
    queries("s488", 488);
    queries("s500", 500);
    queries("s560", 560);
    queries("s600", 600);
    put("verroom: exit\r\n");
    ExitProcess(42);
}
