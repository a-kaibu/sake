/*
 * GetVersionExA の OSVERSIONINFOEXA (dwOSVersionInfoSize 156)。体験版 c02c の Inno Setup の子 trial.tmp は 156 の大きさで問う。
 *
 * 構造を 0xCC で埋め、大きさ 156 で呼んで、答え・最後のエラー (呼ぶ前に 1234 にする)・版・ビルド番号・プラットフォーム、
 * szCSDVersion の 0 でないバイトの数と先頭のバイト、サービスパックの版、wSuiteMask、wProductType、wReserved、構造の後ろを書く。
 * 2 回目は同じ構造を埋め直さずにもう一度呼ぶ。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD major;
    DWORD minor;
    DWORD build;
    DWORD platform;
    char csd[128];
    unsigned short sp_major;
    unsigned short sp_minor;
    unsigned short suite;
    unsigned char product;
    unsigned char reserved;
    DWORD after[2];
} INFOEX;

IMPORT BOOL WINAPI GetVersionExA(INFOEX *info);

#define MARK 1234u
#define OSVERSIONINFOEXA_LEN 156u

static void fill(INFOEX *info) {
    unsigned char *bytes = (unsigned char *)info;
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        bytes[i] = 0xCC;
    }
    info->size = OSVERSIONINFOEXA_LEN;
}

static void ask(const char *name, INFOEX *info) {
    BOOL got;
    DWORD error;
    DWORD i;
    DWORD nonzero = 0;
    SetLastError(MARK);
    got = GetVersionExA(info);
    error = GetLastError();
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    line("size", info->size);
    line("major", info->major);
    line("minor", info->minor);
    line("build", info->build);
    line("platform", info->platform);
    for (i = 0; i < 128; i++) {
        if (info->csd[i] != 0) {
            nonzero++;
        }
    }
    line("csd.first", (unsigned char)info->csd[0]);
    line("csd.nonzero", nonzero);
    line("sp.major", info->sp_major);
    line("sp.minor", info->sp_minor);
    line("suite", info->suite);
    line("product", info->product);
    line("reserved", info->reserved);
    line("after", info->after[0]);
}

void entry(void) {
    INFOEX info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("versionex: start\r\n");
    fill(&info);
    ask("ex", &info);
    ask("ex.again", &info);
    put("versionex: end\r\n");
    ExitProcess(42);
}
