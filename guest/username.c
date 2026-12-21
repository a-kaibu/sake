/*
 * 利用者の名前 (advapi32 の GetUserNameA) の縦断シナリオ。体験版 0b71 は絵を読む前に 260 バイトの入れ物で呼ぶ。
 *
 * 名前は機械ごとに違うので出さず、書いた長さ (終わりの 0 を含む) を字の数と比べた結果、足りない大きさ・ちょうどの大きさ・
 * NULL の入れ物の答えと、入れ物に触れたかを書く。足りないときに大きさへ書く値は、渡した大きさ (given)・要る長さ (size)・その倍
 * (twice) のどれかと、倍との差 (over_twice) で書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define FILL 0xCCu

IMPORT BOOL WINAPI GetUserNameA(char *buffer, DWORD *size);

static char buffer[260];
static DWORD need;

static void ask(const char *label, char *into, DWORD size) {
    DWORD i;
    DWORD written = size;
    DWORD kept = 0;
    BOOL result;
    DWORD error;
    for (i = 0; i < sizeof buffer; i++) {
        ((volatile unsigned char *)buffer)[i] = FILL;
    }
    SetLastError(MARK);
    result = GetUserNameA(into, &written);
    error = GetLastError();
    for (i = 0; i < sizeof buffer; i++) {
        kept += ((unsigned char *)buffer)[i] == FILL;
    }
    put(label);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" size=");
    put_hex(written == need);
    put(" given=");
    put_hex(written == size);
    put(" twice=");
    put_hex(written == need * 2);
    put(" over_twice=");
    put_hex(written == need ? 0 : written - need * 2);
    put(" kept=");
    put_hex(kept == sizeof buffer);
    put(" exact=");
    put_hex(kept == sizeof buffer - need);
    put("\r\n");
}

void entry(void) {
    DWORD size = sizeof buffer;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("first", (DWORD)GetUserNameA(buffer, &size));
    need = length(buffer) + 1;
    line("size", size == need);
    line("longer_than_one", need > 1);
    ask("full", buffer, sizeof buffer);
    ask("exact", buffer, need);
    ask("short", buffer, need - 1);
    ask("one", buffer, 1);
    ask("zero", buffer, 0);
    ask("null.zero", NULL, 0);
    ExitProcess(42);
}
