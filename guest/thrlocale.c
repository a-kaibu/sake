/*
 * kernel32 の SetThreadLocale。設定の後の GetThreadLocale、CP_THREAD_ACP の変換と先頭のバイト、新しいスレッドの地域を書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define CP_THREAD_ACP 3u

typedef unsigned short WCHAR;
typedef unsigned char BYTE;

IMPORT DWORD WINAPI GetThreadLocale(void);
IMPORT BOOL WINAPI SetThreadLocale(DWORD locale);
IMPORT DWORD WINAPI GetACP(void);
IMPORT int WINAPI MultiByteToWideChar(DWORD page, DWORD flags, LPCSTR text, int length, WCHAR *wide, int room);
IMPORT BOOL WINAPI IsDBCSLeadByteEx(DWORD page, BYTE byte);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void field(const char *label, DWORD value) {
    put(label);
    put_hex(value);
    put("\r\n");
}

static void seen(const char *label) {
    static const char two[] = "\x82\xa0";
    WCHAR wide[4];
    wide[0] = 0;
    put(label);
    put("\r\n");
    field("  locale=", GetThreadLocale());
    field("  acp=", GetACP());
    field("  units=", (DWORD)MultiByteToWideChar(CP_THREAD_ACP, 0, two, 2, wide, 4));
    field("  first=", wide[0]);
    field("  lead=", (DWORD)IsDBCSLeadByteEx(CP_THREAD_ACP, 0x82));
}

static void set(const char *label, DWORD locale) {
    SetLastError(MARK);
    answer(label, (DWORD)SetThreadLocale(locale));
    seen("  after");
}

/* 932 と 1252 でない ANSI コードページの地域は、変換の表を持たないので地域の番号だけを書く。 */
static void set_number(const char *label, DWORD locale) {
    SetLastError(MARK);
    answer(label, (DWORD)SetThreadLocale(locale));
    field("  locale=", GetThreadLocale());
}

static DWORD WINAPI other(LPVOID unused) {
    (void)unused;
    seen("new thread");
    return 0;
}

static void spawn(void) {
    HANDLE thread = CreateThread(0, 0, other, 0, 0, 0);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    CloseHandle(thread);
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle((DWORD)-11);
    put("thrlocale: start\r\n");
    seen("start");
    set("ja-JP", 0x411);
    spawn();
    seen("main again");
    set("zero", 0);
    set("ja-JP again", 0x411);
    set("user default", 0x400);
    set("ja-JP third", 0x411);
    set("system default", 0x800);
    set("de-DE", 0x407);
    set("neutral ja", 0x11);
    set("neutral en", 9);
    set("invariant", 0x7F);
    set_number("ru-RU", 0x419);
    set_number("zh-CN", 0x804);
    set_number("ko-KR", 0x412);
    set_number("unicode only", 0x439);
    set_number("unknown", 0xFFFF);
    set("sorted de", 0x10407);
    set("wrong sort", 0x70409);
    set("custom default", 0xC00);
    set("custom unspecified", 0x1000);
    ExitProcess(42);
}
