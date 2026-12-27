/*
 * CopyIcon の、標準のカーソル・CreateCursor のカーソル・資源のアイコンの写し (user32)。写しを壊して戻り値と最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

IMPORT HANDLE WINAPI CopyIcon(HANDLE icon);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT BOOL WINAPI DestroyCursor(HANDLE icon);
IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI CreateCursor(HANDLE instance, int x, int y, int width, int height, const void *and_bits, const void *xor_bits);

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234);
}

static void copies(const char *name, HANDLE source) {
    HANDLE copy;
    put(name);
    put("\r\n");
    SetLastError(1234);
    row("  source", source != NULL);
    copy = CopyIcon(source);
    row("  copy", copy != NULL);
    row("  same", copy == source);
    row("  destroy_icon", (DWORD)DestroyIcon(copy));
    row("  destroy_icon.again", (DWORD)DestroyIcon(copy));
    copy = CopyIcon(source);
    row("  destroy_cursor", (DWORD)DestroyCursor(copy));
    row("  source.destroy", (DWORD)DestroyIcon(source));
    row("  copy.after", CopyIcon(source) != NULL);
}

void entry(void) {
    static const BYTE BITS[128];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("copyrest: start\r\n");
    copies("arrow", LoadCursorA(NULL, (LPCSTR)32512));
    copies("created.cursor", CreateCursor(GetModuleHandleA(NULL), 0, 0, 32, 32, BITS, BITS));
    copies("resource", LoadIconA(GetModuleHandleA(NULL), (LPCSTR)101));
    put("copyrest: end\r\n");
    ExitProcess(42);
}
