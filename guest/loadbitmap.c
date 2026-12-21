/*
 * 資源のビットマップを読む縦断シナリオ (user32 の LoadBitmapA)。RAR の自己展開の実行ファイル (Interheart の
 * 体験版ほか) は起動でロゴ (4 ビットの RLE4) を読む。
 *
 * 資源 (guest/loadbitmap.rc) は 13×7 の 1・4・8 (色の数を絞ったものも)・16 (555 と BI_BITFIELDS の 565)・24・
 * 32 (BI_RGB と BI_BITFIELDS)・上から並べた 24・BITMAPCOREHEADER の 8・RLE8・RLE4 (飛ばす・行を終える・
 * 早く終える符号を含む)。それぞれについて、ハンドルの有無と最後のエラー、GetObjectType、GetObjectA の BITMAP
 * (型・幅・高さ・行のバイト数・planes・ビット数・画素の場所の有無)、GetBitmapBits の画素 (上の行から) を書く。
 * 続けて、名前の資源 (大文字と小文字)、無い番号と名前、NULL のモジュールに無い番号を書く。
 */
#include "gdi.h"
#include "out.h"

IMPORT HBITMAP WINAPI LoadBitmapA(HANDLE instance, const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG size, LPVOID bits);

#define MARK 1234u

static DWORD pixels[4096];

static void show(const char *name, HANDLE instance, const char *resource) {
    HBITMAP bitmap;
    DWORD error;
    BITMAP info;
    int got;
    LONG copied, i;
    SetLastError(MARK);
    bitmap = LoadBitmapA(instance, resource);
    error = GetLastError();
    put(name);
    put(bitmap == NULL ? " null" : " loaded");
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (bitmap == NULL) {
        return;
    }
    line("  type", GetObjectType(bitmap));
    got = GetObjectA(bitmap, sizeof info, &info);
    put("  object=");
    put_hex((DWORD)got);
    put(" bm_type=");
    put_hex((DWORD)info.type);
    put(" width=");
    put_hex((DWORD)info.width);
    put(" height=");
    put_hex((DWORD)info.height);
    put(" width_bytes=");
    put_hex((DWORD)info.width_bytes);
    put(" planes=");
    put_hex(info.planes);
    put(" bits_pixel=");
    put_hex(info.bits_pixel);
    put(" bits_null=");
    put_hex((DWORD)(info.bits == NULL));
    put("\r\n");
    for (i = 0; i < 4096; i++) {
        pixels[i] = 0xCDCDCDCDu;
    }
    copied = GetBitmapBits(bitmap, (LONG)sizeof pixels, pixels);
    line("  copied", (DWORD)copied);
    if (info.bits_pixel == 32 && info.width > 0 && info.height > 0 && info.width * info.height <= 4096) {
        LONG x, y;
        for (y = 0; y < info.height; y++) {
            put("  row");
            for (x = 0; x < info.width; x++) {
                put(" ");
                put_hex(pixels[y * info.width + x]);
            }
            put("\r\n");
        }
    }
    line("  deleted", (DWORD)DeleteObject(bitmap));
}

static const char *names[] = {"mono", "four", "eight", "eightused", "rgb555", "rgb565", "rgb24", "rgb32", "bitfields32", "topdown", "core8", "rle8", "rle4"};

void entry(void) {
    HANDLE self;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadbitmap: start\r\n");
    self = GetModuleHandleA(NULL);
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        show(names[i], self, (const char *)(i + 1));
    }
    show("named", self, "NAMED");
    show("named_lower", self, "named");
    show("missing_id", self, (const char *)99);
    show("missing_name", self, "NOPE");
    put("loadbitmap: end\r\n");
    ExitProcess(42);
}
