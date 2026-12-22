/*
 * OLE を初期化した後で、プロセスで最初に ProgID を引く ole32 の CLSIDFromString。体験版 206195984562 (WinRAR の自己解凍書庫)
 * と同じ順で、答え・最後のエラー・書いた GUID (先に 0xAA で埋める) を書く。COM を閉じた後の三度目も問う。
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("clsidole: start\r\n");
    line("ole", (DWORD)OleInitialize(NULL));
    one("first", L"Shell.Explorer");
    one("second", L"Shell.Explorer");
    OleUninitialize();
    one("closed", L"Shell.Explorer");
    put("clsidole: end\r\n");
    ExitProcess(42);
}
