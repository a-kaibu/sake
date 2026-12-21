/*
 * 書き込める節に置いた import の表を問う縦断シナリオ (kernel32 の VirtualQuery)。Delphi の実行ファイルは import の表
 * (.idata) を書き込める節に置き、ローダーはそこへ関数のアドレスを書く。起動の後でイメージの書き込める節を
 * VirtualQuery で問う体験版がある。
 *
 * このゲストは .rdata (import の表を含む) を書き込める節にして作る (/SECTION:.rdata,RW)。イメージの先頭から終わりまで
 * VirtualQuery の並びを書く: 先頭のイメージの基底との差、大きさ、状態、権限、種類。最後に import の表 (データの
 * ディレクトリの 12 番) のページの権限を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#pragma comment(linker, "/SECTION:.rdata,RW")

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

static void region(const char *name, DWORD image, const Info *info) {
    put(name);
    put("=");
    put_hex(info->base - image);
    put(" size=");
    put_hex(info->size);
    put(" state=");
    put_hex(info->state);
    put(" protect=");
    put_hex(info->protect);
    put(" type=");
    put_hex(info->type);
    put("\r\n");
}

void entry(void) {
    DWORD image = (DWORD)GetModuleHandleA(NULL);
    const unsigned char *bytes = (const unsigned char *)image;
    DWORD header = *(const DWORD *)(bytes + 0x3C);
    DWORD size_of_image = *(const DWORD *)(bytes + header + 24 + 56);
    DWORD iat = *(const DWORD *)(bytes + header + 24 + 96 + 8 * 12);
    DWORD at = image;
    Info info;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imgiat: start\r\n");
    while (at < image + size_of_image) {
        if (VirtualQuery((const void *)at, &info, sizeof info) != sizeof info || info.size == 0) {
            put("query failed\r\n");
            break;
        }
        region("region", image, &info);
        at = info.base + info.size;
    }
    VirtualQuery((const void *)(image + iat), &info, sizeof info);
    region("iat", image, &info);
    put("imgiat: exit\r\n");
    ExitProcess(42);
}
