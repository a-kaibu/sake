/*
 * DrawTextA の縦断シナリオ (user32)。起動時のテキストの計測や静かな描画で使う。
 *
 * - NULL の文字列は 0 で最後のエラーを変えない
 * - 空でない一行は既定のフォントの高さ 18 を返す
 * - 長さ 0 は 0、長さ -1 は終端まで
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、
 * 標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT int WINAPI DrawTextA(void *dc, const char *text, int count, void *rect, unsigned int format);
IMPORT void *WINAPI GetDC(void *window);
IMPORT int WINAPI ReleaseDC(void *window, void *dc);

#define MARK 1234u

static void one(const char *name, void *dc, const char *text, int count, void *rect, unsigned int format) {
    int result;
    SetLastError(MARK);
    result = DrawTextA(dc, text, count, rect, format);
    put(name);
    put("=");
    put_hex((unsigned int)result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    void *dc;
    int rect[4] = { 0, 0, 100, 100 };
    static const char ab[3] = { 'a', 'b', 0 };

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = GetDC(0);

    one("nulltext", dc, 0, 2, rect, 0);
    one("zerolen", dc, ab, 0, rect, 0);
    one("simple", dc, ab, 2, rect, 0);
    one("terminated", dc, ab, -1, rect, 0);

    ReleaseDC(0, dc);
    put("drawtext: exit\r\n");
    ExitProcess(42);
}
