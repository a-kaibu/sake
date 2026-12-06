/*
 * OS の版の縦断シナリオ (kernel32 の GetVersionExA・GetVersion):
 *
 * - OSVERSIONINFOA の大きさで、版・ビルド番号・プラットフォーム・szCSDVersion の 0 でないバイト と、
 *   構造の後ろを書かないこと。互換の宣言の無い実行ファイルなので、Windows 8 以後の Windows は 6.2.9200。
 * - 大きさ 0 と、OSVERSIONINFOA より 1 小さい・大きい大きさ。
 * - GetVersion の値 (下位の語に版、上位の語にビルド番号) と最後のエラー。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD major;
    DWORD minor;
    DWORD build;
    DWORD platform;
    char csd[128];
    DWORD after[4];
} INFO;

IMPORT BOOL WINAPI GetVersionExA(INFO *info);
IMPORT DWORD WINAPI GetVersion(void);

#define MARK 1234u
#define OSVERSIONINFOA_LEN 148u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void fill(INFO *info, DWORD size) {
    unsigned char *bytes = (unsigned char *)info;
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        bytes[i] = 0xCC;
    }
    info->size = size;
}

void entry(void) {
    INFO info;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("version: start\r\n");
    fill(&info, OSVERSIONINFOA_LEN);
    SetLastError(MARK);
    result("ok", (DWORD)GetVersionExA(&info));
    line("size", info.size);
    line("major", info.major);
    line("minor", info.minor);
    line("build", info.build);
    line("platform", info.platform);
    put("csd.nonzero=");
    for (i = 0; i < 128; i++) {
        if (info.csd[i] != 0) {
            put_hex(i);
            put(":");
            put_hex((unsigned char)info.csd[i]);
            put(" ");
        }
    }
    put("\r\n");
    line("after", info.after[0]);
    fill(&info, 0);
    SetLastError(MARK);
    result("size0", (DWORD)GetVersionExA(&info));
    line("size0.major", info.major);
    fill(&info, OSVERSIONINFOA_LEN - 1);
    SetLastError(MARK);
    result("smaller", (DWORD)GetVersionExA(&info));
    fill(&info, OSVERSIONINFOA_LEN + 1);
    SetLastError(MARK);
    result("larger", (DWORD)GetVersionExA(&info));
    SetLastError(MARK);
    result("getversion", GetVersion());
    put("version: exit\r\n");
    ExitProcess(42);
}
