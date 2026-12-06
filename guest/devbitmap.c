/*
 * 画面と同じ形式のビットマップ (CreateCompatibleBitmap) の画素の縦断シナリオ。吉里吉里2 は画面の DC から 1x1 の
 * ビットマップを作ってメモリ DC に選び、SetPixel と GetPixel で画面の色の深さを確かめる。
 *
 * - CreateCompatibleBitmap(画面の DC) の GetObjectA (BITMAP の欄) と、メモリ DC から作ったもの (白黒)。
 * - メモリ DC に選んだ時の前のビットマップ、最初の画素、SetPixel の答えと GetPixel の値 (吉里吉里2 の値と、色の丸め)、
 *   範囲の外の画素、別の DC に選ぶ、選んだまま消す、戻した後に消す。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    LONG type;
    LONG width;
    LONG height;
    LONG width_bytes;
    unsigned short planes;
    unsigned short bits_pixel;
    void *bits;
} BITMAP_INFO;

IMPORT HANDLE WINAPI GetDC(HANDLE hwnd);
IMPORT int WINAPI ReleaseDC(HANDLE hwnd, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HANDLE dc, int width, int height);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT DWORD WINAPI SetPixel(HANDLE dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);

#define MARK 1234u

static void describe(const char *name, HANDLE bitmap) {
    BITMAP_INFO info;
    int answer;
    info.type = 0x11111111;
    info.bits = (void *)0x22222222;
    SetLastError(MARK);
    answer = GetObjectA(bitmap, sizeof info, &info);
    put(name);
    put(" answer=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" type=");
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
    put(" bits=");
    put_hex((DWORD)info.bits);
    put("\r\n");
}

static void pixel(const char *name, HANDLE dc, int x, int y, DWORD color) {
    DWORD set;
    DWORD got;
    SetLastError(MARK);
    set = SetPixel(dc, x, y, color);
    put(name);
    put(" set=");
    put_hex(set);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    got = GetPixel(dc, x, y);
    put(" got=");
    put_hex(got);
    put(" got.error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE screen;
    HANDLE memory;
    HANDLE other;
    HANDLE bitmap;
    HANDLE wide;
    HANDLE mono;
    HANDLE previous;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("devbitmap: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    other = CreateCompatibleDC(screen);

    SetLastError(MARK);
    bitmap = CreateCompatibleBitmap(screen, 1, 1);
    line("create.ok", bitmap != NULL);
    line("create.error", GetLastError());
    describe("object", bitmap);
    wide = CreateCompatibleBitmap(screen, 5, 3);
    describe("object.wide", wide);
    mono = CreateCompatibleBitmap(memory, 4, 2);
    describe("object.mono", mono);

    SetLastError(MARK);
    previous = SelectObject(memory, bitmap);
    line("select.ok", previous != NULL);
    line("select.error", GetLastError());
    SetLastError(MARK);
    line("first.pixel", GetPixel(memory, 0, 0));
    line("first.error", GetLastError());
    pixel("krkr.fe", memory, 0, 0, 0xFE0000u);
    pixel("krkr.ff", memory, 0, 0, 0xFF0000u);
    pixel("black", memory, 0, 0, 0);
    pixel("mixed", memory, 0, 0, 0x123456u);
    pixel("palette_index", memory, 0, 0, 0x01000005u);
    pixel("palette_rgb", memory, 0, 0, 0x02336699u);
    pixel("outside", memory, 1, 0, 0x00FF00u);
    pixel("negative", memory, -1, 0, 0x00FF00u);

    SetLastError(MARK);
    line("select.other", SelectObject(other, bitmap) != NULL);
    line("select.other.error", GetLastError());
    SetLastError(MARK);
    line("delete.selected", DeleteObject(bitmap));
    line("delete.selected.error", GetLastError());
    SetLastError(MARK);
    line("restore", SelectObject(memory, previous) == bitmap);
    SetLastError(MARK);
    line("delete", DeleteObject(bitmap));
    line("delete.error", GetLastError());

    SelectObject(memory, wide);
    SetLastError(MARK);
    line("wide.first", GetPixel(memory, 4, 2));
    pixel("wide.corner", memory, 4, 2, 0x00ABCDEFu);
    line("wide.other", GetPixel(memory, 3, 2));
    SelectObject(memory, previous);
    DeleteObject(wide);

    SelectObject(memory, mono);
    pixel("mono.white", memory, 1, 1, 0xFFFFFFu);
    pixel("mono.gray", memory, 1, 1, 0x808080u);
    pixel("mono.dark", memory, 1, 1, 0x7F7F7Fu);
    SelectObject(memory, previous);
    DeleteObject(mono);

    DeleteDC(other);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("devbitmap: exit\r\n");
    ExitProcess(42);
}
