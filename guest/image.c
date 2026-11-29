/*
 * 資源の像の縦断シナリオ (user32 の LoadImageA):
 *
 * - 資源のディレクトリの無い実行ファイルから、名前と番号 (MAKEINTRESOURCE) で、アイコン・ビットマップ・
 *   カーソルを、既定の色と既定の大きさで読もうとする。どれも NULL と ERROR_RESOURCE_DATA_NOT_FOUND。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadImageA(HANDLE instance, LPCSTR name, DWORD type, int cx, int cy, DWORD flags);

#define MARK 1234u
#define IMAGE_BITMAP 0u
#define IMAGE_ICON 1u
#define IMAGE_CURSOR 2u
#define LR_DEFAULTSIZE 0x0040u
#define LR_SHARED 0x8000u

static HANDLE self;

static void load(const char *name, LPCSTR resource, DWORD type, int size, DWORD flags) {
    HANDLE image;
    DWORD error;
    SetLastError(MARK);
    image = LoadImageA(self, resource, type, size, size, flags);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)image);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("image: start\r\n");
    self = GetModuleHandleA(NULL);
    load("icon.name", "SAKE_ICON", IMAGE_ICON, 0, 0);
    load("icon.number", (LPCSTR)1, IMAGE_ICON, 0, 0);
    load("icon.default_size", "SAKE_ICON", IMAGE_ICON, 0, LR_DEFAULTSIZE);
    load("icon.sized", "SAKE_ICON", IMAGE_ICON, 32, 0);
    load("icon.shared", (LPCSTR)1, IMAGE_ICON, 0, LR_SHARED);
    load("bitmap.name", "SAKE_BITMAP", IMAGE_BITMAP, 0, 0);
    load("bitmap.number", (LPCSTR)2, IMAGE_BITMAP, 0, 0);
    load("cursor.name", "SAKE_CURSOR", IMAGE_CURSOR, 0, 0);
    load("cursor.number", (LPCSTR)3, IMAGE_CURSOR, 0, LR_DEFAULTSIZE);
    put("image: exit\r\n");
    ExitProcess(42);
}
