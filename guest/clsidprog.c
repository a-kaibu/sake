/*
 * ole32 の CLSIDFromString。体験版 206195984562 (WinRAR の自己解凍書庫) は説明の文を出すブラウザーの部品のクラスを
 * CLSIDFromString(L"Shell.Explorer") で引く。
 *
 * COM を初期化しないまま、波括弧の GUID (大文字と小文字、短い・長い・区切りの違う・途中で十六進でない) と空と NULL を渡し、
 * その後で ProgID (大文字と小文字・版つき) を渡す。答え・最後のエラー・書いた GUID (先に 0xAA で埋める) を書く。
 * 最後のエラーは、プロセスで最初に ProgID を引いたときだけ変わる。OLE を初期化した後の最初の一回は guest/clsidole.c が問う。
 */
#include "out.h"

typedef long HRESULT;
typedef unsigned short WCHAR;

IMPORT HRESULT WINAPI CLSIDFromString(const WCHAR *text, void *clsid);

#define MARK 1234u

static void one(const char *label, const WCHAR *text) {
    union {
        unsigned char bytes[16];
        DWORD words[4];
    } id;
    HRESULT got;
    DWORD error;
    int i;
    for (i = 0; i < 16; i++) {
        id.bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    got = CLSIDFromString(text, &id);
    error = GetLastError();
    put(label);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex(id.words[i]);
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clsidprog: start\r\n");
    one("guid", L"{8856F961-340A-11D0-A96B-00C04FD705A2}");
    one("guid.lower", L"{8856f961-340a-11d0-a96b-00c04fd705a2}");
    one("guid.unregistered", L"{01234567-89AB-CDEF-0123-456789ABCDEF}");
    one("guid.short", L"{8856F961-340A-11D0-A96B-00C04FD705A}");
    one("guid.long", L"{8856F961-340A-11D0-A96B-00C04FD705A2}x");
    one("guid.unclosed", L"{8856F961-340A-11D0-A96B-00C04FD705A2");
    one("guid.brace", L"{");
    one("data1.first", L"{G856F961-340A-11D0-A96B-00C04FD705A2}");
    one("data1.middle", L"{8856G961-340A-11D0-A96B-00C04FD705A2}");
    one("data1.end", L"{8856F961+340A-11D0-A96B-00C04FD705A2}");
    one("data1.cut", L"{8856F961");
    one("data2.middle", L"{8856F961-34GA-11D0-A96B-00C04FD705A2}");
    one("data2.end", L"{8856F961-340A+11D0-A96B-00C04FD705A2}");
    one("data3.middle", L"{8856F961-340A-11G0-A96B-00C04FD705A2}");
    one("data3.end", L"{8856F961-340A-11D0+A96B-00C04FD705A2}");
    one("byte0", L"{8856F961-340A-11D0-AG6B-00C04FD705A2}");
    one("byte1", L"{8856F961-340A-11D0-A9G6-00C04FD705A2}");
    one("byte1.end", L"{8856F961-340A-11D0-A96B+00C04FD705A2}");
    one("byte2", L"{8856F961-340A-11D0-A96B-0GC04FD705A2}");
    one("byte7", L"{8856F961-340A-11D0-A96B-00C04FD705G2}");
    one("byte7.wide", L"{8856F961-340A-11D0-A96B-00C04FD705A\xFF12}");
    one("empty", L"");
    one("null", NULL);
    one("progid", L"Shell.Explorer");
    one("progid.again", L"Shell.Explorer");
    one("progid.lower", L"shell.explorer");
    one("progid.upper", L"SHELL.EXPLORER");
    one("progid.v2", L"Shell.Explorer.2");
    one("progid.v1", L"Shell.Explorer.1");
    put("clsidprog: end\r\n");
    ExitProcess(42);
}
