/*
 * ole32 の CLSIDFromString。体験版 206195984562 (WinRAR の自己解凍書庫) は説明の文を出すブラウザーの部品のクラスを
 * CLSIDFromString(L"Shell.Explorer") で引く。
 *
 * COM を初期化する前と後に、ProgID (大文字と小文字・版つき)・波括弧の GUID (大文字と小文字、短い・長い・区切りの違う・括弧の無い)・
 * 無い ProgID・空・NULL を渡し、答え・最後のエラー・書いた GUID (先に 0xAA で埋める) を書く。
 */
#include "out.h"

typedef long HRESULT;
typedef unsigned short WCHAR;

IMPORT HRESULT WINAPI CLSIDFromString(const WCHAR *text, void *clsid);
IMPORT HRESULT WINAPI OleInitialize(LPVOID reserved);
IMPORT void WINAPI OleUninitialize(void);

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

static void all(void) {
    one("progid", L"Shell.Explorer");
    one("progid.lower", L"shell.explorer");
    one("progid.upper", L"SHELL.EXPLORER");
    one("progid.v2", L"Shell.Explorer.2");
    one("progid.v1", L"Shell.Explorer.1");
    one("progid.space", L"Shell.Explorer ");
    one("progid.missing", L"Sake.NoSuchClass");
    one("guid", L"{8856F961-340A-11D0-A96B-00C04FD705A2}");
    one("guid.lower", L"{8856f961-340a-11d0-a96b-00c04fd705a2}");
    one("guid.unregistered", L"{01234567-89AB-CDEF-0123-456789ABCDEF}");
    one("guid.short", L"{8856F961-340A-11D0-A96B-00C04FD705A}");
    one("guid.long", L"{8856F961-340A-11D0-A96B-00C04FD705A2}x");
    one("guid.unclosed", L"{8856F961-340A-11D0-A96B-00C04FD705A2");
    one("guid.dash", L"{8856F961+340A-11D0-A96B-00C04FD705A2}");
    one("guid.digit", L"{8856F961-340A-11D0-A96B-00C04FD705G2}");
    one("guid.first", L"{G856F961-340A-11D0-A96B-00C04FD705A2}");
    one("guid.bare", L"8856F961-340A-11D0-A96B-00C04FD705A2");
    one("empty", L"");
    one("null", NULL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clsidprog: start\r\n");
    all();
    put("ole=");
    put_hex((DWORD)OleInitialize(NULL));
    put("\r\n");
    all();
    OleUninitialize();
    put("clsidprog: end\r\n");
    ExitProcess(42);
}
