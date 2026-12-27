/*
 * LoadBitmapW のゲスト (user32)。資源は guest/loadbitmap.rc と同じ。番号の名前、大文字と小文字の名前、"#" と番号の名前、
 * 無い番号と名前、NULL のモジュールの系のビットマップを、ハンドルの有無と最後のエラー、大きさと画素の和で確かめる。
 */
#include "gdi.h"
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HBITMAP WINAPI LoadBitmapW(HANDLE instance, const WCHAR *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG size, LPVOID bits);

#define MARK 1234u

static DWORD pixels[4096];

static void show(const char *name, HANDLE instance, const WCHAR *resource) {
    HBITMAP bitmap;
    DWORD error, sum = 0;
    BITMAP info;
    LONG copied, i;
    SetLastError(MARK);
    bitmap = LoadBitmapW(instance, resource);
    error = GetLastError();
    put(name);
    put(bitmap == NULL ? " null" : " loaded");
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (bitmap == NULL) {
        return;
    }
    GetObjectA(bitmap, sizeof info, &info);
    line("  width", (DWORD)info.width);
    line("  height", (DWORD)info.height);
    copied = GetBitmapBits(bitmap, (LONG)sizeof pixels, pixels);
    line("  copied", (DWORD)copied);
    for (i = 0; i < copied / 4; i++) {
        sum = sum * 31 + pixels[i];
    }
    line("  sum", sum);
    line("  deleted", (DWORD)DeleteObject(bitmap));
}

void entry(void) {
    HANDLE self;
    DWORD i;
    char name[] = "id.00";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadbitmapw: start\r\n");
    self = GetModuleHandleA(NULL);
    for (i = 1; i <= 13; i++) {
        name[3] = (char)('0' + i / 10);
        name[4] = (char)('0' + i % 10);
        show(name, self, (const WCHAR *)i);
    }
    show("named", self, L"NAMED");
    show("named_lower", self, L"named");
    show("number_name", self, L"#2");
    show("missing_id", self, (const WCHAR *)99);
    show("missing_name", self, L"NOPE");
    show("empty_name", self, L"");
    show("system_close", NULL, (const WCHAR *)32754);
    put("loadbitmapw: end\r\n");
    ExitProcess(42);
}
