/*
 * ファイルのフォントの登録 (gdi32 の AddFontResourceExA・RemoveFontResourceExA)。Liar-soft のゲームは起動で
 * AddFontResourceExA("Inconsolata_gt.ttf", FR_PRIVATE, 0) を、ゲームのフォルダーに無い名前で呼ぶ。
 *
 * - missing.*: 無いファイルの登録と外す答え、最後のエラー (FR_PRIVATE と 0 の旗)。
 *
 * あるファイルの登録の測定 (登録の数・重ねた登録・外す答え) は docs/measured/gdi32.md に残した。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT int WINAPI AddFontResourceExA(const char *name, DWORD flags, void *reserved);
IMPORT BOOL WINAPI RemoveFontResourceExA(const char *name, DWORD flags, void *reserved);

#define MARK 1234u
#define FR_PRIVATE 0x10u


static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontfile: start\r\n");
    SetLastError(MARK);
    result("missing.private", (DWORD)AddFontResourceExA("Inconsolata_gt.ttf", FR_PRIVATE, NULL));
    result("missing.public", (DWORD)AddFontResourceExA("Inconsolata_gt.ttf", 0, NULL));
    result("missing.remove", (DWORD)RemoveFontResourceExA("Inconsolata_gt.ttf", FR_PRIVATE, NULL));
    put("fontfile: exit\r\n");
    ExitProcess(42);
}
