/*
 * 版の情報の大きさの UTF-16 版の縦断シナリオ (version の GetFileVersionInfoSizeW)。Unicode の体験版は起動で自分の
 * 実行ファイルの版の情報の大きさを GetFileVersionInfoSizeW で読む。資源は guest/verw.rc (guest/krkrpaths.rc と同じ)。
 *
 * - own: 自分の実行ファイルの大きさ・ハンドルの出力・最後のエラー (前に 1234 にする)。own_null: ハンドルの出力が NULL。
 * - missing: 無いファイルの大きさ・ハンドルの出力・最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeW(const unsigned short *name, DWORD *handle);

#define MARK 1234u

static const unsigned short MISSING[] = {'s','a','k','e','-','m','i','s','s','i','n','g','.','e','x','e',0};

static void row(const char *name, DWORD size, DWORD handle) {
    put(name);
    put(".size=");
    put_hex(size);
    put(" handle=");
    put_hex(handle);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    char path[260];
    unsigned short wide[260];
    DWORD i, size, handle;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verw: start\r\n");
    GetModuleFileNameA(NULL, path, sizeof path);
    for (i = 0; i < 259 && path[i] != 0; i++) {
        wide[i] = (unsigned char)path[i];
    }
    wide[i] = 0;
    handle = 0x5A5A5A5Au;
    SetLastError(MARK);
    size = GetFileVersionInfoSizeW(wide, &handle);
    row("own", size, handle);
    SetLastError(MARK);
    size = GetFileVersionInfoSizeW(wide, NULL);
    row("own_null", size, 0);
    handle = 0x5A5A5A5Au;
    SetLastError(MARK);
    size = GetFileVersionInfoSizeW(MISSING, &handle);
    row("missing", size, handle);
    put("verw: exit\r\n");
    ExitProcess(42);
}
