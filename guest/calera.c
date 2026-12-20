/*
 * 暦の情報の列挙 (kernel32 の EnumCalendarInfoA) が、プロセスで初めて元号を読むときに最後のエラーを 0 にするのは
 * どの問い合わせかを確かめるゲスト。guest/calinfo.c では和暦の CAL_IYEAROFFSETRANGE を最初に問うた一度だけ
 * 最後のエラーが 0 になった。Delphi の SysUtils は CAL_SERASTRING を先に問うので、元号の名前を先に問うた順を書く。
 *
 * 日本語 (日本) の地域で、グレゴリオ暦の元号の名前、和暦の暦の番号、和暦の元号の名前 (二度)、和暦の元号の始まりの年、
 * 全ての暦の元号の名前の順に問い、呼び戻しに渡った文字列の数、関数の値、最後のエラーを書く。呼び戻しは最後のエラーを
 * 5678 にするので、0 にするのが呼び戻しの前か後かも分かる。
 */
#include "out.h"

typedef BOOL(WINAPI *CalendarProc)(char *text);
IMPORT BOOL WINAPI EnumCalendarInfoA(CalendarProc proc, DWORD locale, DWORD calendar, DWORD type);

#define MARK 1234u
#define CALLBACK_MARK 5678u

static DWORD calls;

static BOOL WINAPI collect(char *text) {
    (void)text;
    calls++;
    SetLastError(CALLBACK_MARK);
    return TRUE;
}

static void query(DWORD calendar, DWORD type) {
    DWORD got, error;
    calls = 0;
    put("enum calendar=");
    put_hex(calendar);
    put(" type=");
    put_hex(type);
    put(":");
    SetLastError(MARK);
    got = (DWORD)EnumCalendarInfoA(collect, 0x0411u, calendar, type);
    error = GetLastError();
    put(" returned=");
    put_hex(got);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put(" calls=");
    put_hex(calls);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("calera: start\r\n");
    query(1u, 4u);
    query(3u, 1u);
    query(3u, 4u);
    query(3u, 4u);
    query(3u, 3u);
    query(0xFFFFFFFFu, 4u);
    put("calera: end\r\n");
    ExitProcess(42);
}
