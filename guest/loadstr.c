/*
 * 文字列の資源を読む縦断シナリオ (user32 の LoadStringA、資源は guest/loadstr.rc):
 *
 * - 言語の無い (LANG_NEUTRAL) 表の文字列: 足りる受け取り先、ASCII でない文字 (1252 で 1 バイト)、
 *   16 個ずつの塊の大きな番号 (65348)。
 * - 受け取り先の長さ: 文字列より短い (5)、1、0。
 * - 無い文字列: 在る塊の中の空き、塊ごと無い番号。
 * - 1252 の 0xA0 から 0xFF と 0x80 から 0x9F の文字 (変換の表、全てのバイトを書く)。
 * - ドイツ語 (0x0407) だけの表の文字列 (言語が合わなくても読むか)。
 * - hInstance が NULL。
 *
 * 各行の前に最後のエラーを 1234 にし、受け取り先を 'x' で埋めてから呼ぶ。値、最後のエラー、受け取り先の
 * 先頭の 12 バイト (変換の表は 130 バイト、16 進) を書く。1252 の設定で比べる (ASCII でない文字の変換が 1252)。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringA(HANDLE instance, DWORD id, char *buffer, int size);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, const char *name, const char *type);
IMPORT int WINAPI SetThreadLocale(DWORD locale);

#define MARK 1234u
#define FILL 160

static char buffer[FILL];

static void loaded_shown(const char *name, HANDLE instance, DWORD id, int size, int shown);

static void loaded(const char *name, HANDLE instance, DWORD id, int size) {
    loaded_shown(name, instance, id, size, 12);
}

static void loaded_shown(const char *name, HANDLE instance, DWORD id, int size, int shown) {
    int got;
    DWORD error;
    int i;
    for (i = 0; i < FILL; i++) {
        buffer[i] = 'x';
    }
    SetLastError(MARK);
    got = LoadStringA(instance, id, buffer, size);
    error = GetLastError();
    put(name);
    put(".ret=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" bytes=");
    for (i = 0; i < shown; i++) {
        const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[((unsigned char)buffer[i]) >> 4];
        pair[1] = digits[((unsigned char)buffer[i]) & 0xF];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE exe;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadstr: start\r\n");
    exe = GetModuleHandleA(NULL);
    loaded("neutral.hello", exe, 1, FILL);
    loaded("neutral.latin", exe, 2, FILL);
    loaded("neutral.high", exe, 65348, FILL);
    loaded_shown("neutral.western", exe, 3, FILL, 130);
    loaded("size.short", exe, 20, 5);
    loaded("size.one", exe, 20, 1);
    loaded("size.zero", exe, 20, 0);
    loaded("missing.in_block", exe, 4, FILL);
    loaded("missing.block", exe, 5000, FILL);
    loaded("german.only", exe, 100, FILL);
    loaded("both.which", exe, 200, FILL);
    loaded("two.nonneutral", exe, 201, FILL);
    loaded("jp.vs.de", exe, 202, FILL);
    {
        /* FindResourceA の言語の規則 — 塊ごと: 1 は中立だけ、7 はドイツ語だけ、13 は中立+ドイツ語 */
        put("findres.block1=");
        put_hex((DWORD)(FindResourceA(exe, (const char *)1, (const char *)6) != 0));
        put("\r\n");
        put("findres.block7=");
        put_hex((DWORD)(FindResourceA(exe, (const char *)7, (const char *)6) != 0));
        put("\r\n");
        put("findres.block13=");
        put_hex((DWORD)(FindResourceA(exe, (const char *)13, (const char *)6) != 0));
        put("\r\n");
        put("findres.block21=");
        put_hex((DWORD)(FindResourceA(exe, (const char *)21, (const char *)6) != 0));
        put("\r\n");
    }
    loaded("ls320.deen", exe, 320, FILL);
    loaded("null.instance", NULL, 1, FILL);
    put("loadstr: exit\r\n");
    ExitProcess(42);
}
