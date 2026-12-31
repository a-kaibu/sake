/* x64 の wininet: ハンドルと呼び出し側の値は 8 バイト。受け付ける型の並びの番地も 8 バイトずつ。
 * InternetQueryOption の親のハンドルと呼び出し側の値は番地の幅で返る。通信はしない。ハンドルの値は書かない。 */
#include "row.h"

typedef __UINTPTR_TYPE__ DWORD_PTR;
typedef unsigned short WCHAR;

IMPORT void *WINAPI InternetOpenA(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
IMPORT void *WINAPI InternetOpenW(const WCHAR *agent, DWORD type, const WCHAR *proxy, const WCHAR *bypass, DWORD flags);
IMPORT void *WINAPI InternetConnectA(void *net, const char *host, DWORD port, const char *user, const char *password, DWORD service, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI InternetConnectW(void *net, const WCHAR *host, DWORD port, const WCHAR *user, const WCHAR *password, DWORD service, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI HttpOpenRequestA(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI HttpOpenRequestW(void *connection, const WCHAR *verb, const WCHAR *path, const WCHAR *version, const WCHAR *referrer, const WCHAR **accept, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI HttpAddRequestHeadersA(void *request, const char *headers, DWORD length, DWORD modifiers);
IMPORT BOOL WINAPI HttpAddRequestHeadersW(void *request, const WCHAR *headers, DWORD length, DWORD modifiers);
IMPORT BOOL WINAPI HttpQueryInfoA(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
IMPORT BOOL WINAPI HttpQueryInfoW(void *request, DWORD info, void *buffer, DWORD *length, DWORD *index);
IMPORT BOOL WINAPI HttpSendRequestA(void *request, const char *headers, DWORD length, void *body, DWORD size);
IMPORT BOOL WINAPI InternetReadFile(void *request, void *buffer, DWORD length, DWORD *count);
IMPORT BOOL WINAPI InternetQueryDataAvailable(void *request, DWORD *bytes, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI InternetCloseHandle(void *handle);
typedef void(WINAPI *Status)(void *handle, DWORD_PTR context, DWORD status, void *info, DWORD length);
IMPORT Status WINAPI InternetSetStatusCallbackA(void *handle, Status callback);
IMPORT Status WINAPI InternetSetStatusCallbackW(void *handle, Status callback);
IMPORT void *WINAPI InternetOpenUrlA(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD_PTR context);
IMPORT void *WINAPI InternetOpenUrlW(void *net, const WCHAR *url, const WCHAR *headers, DWORD length, DWORD flags, DWORD_PTR context);
IMPORT BOOL WINAPI InternetSetOptionA(void *handle, DWORD option, void *buffer, DWORD length);
IMPORT BOOL WINAPI InternetSetOptionW(void *handle, DWORD option, void *buffer, DWORD length);
IMPORT BOOL WINAPI InternetQueryOptionA(void *handle, DWORD option, void *buffer, DWORD *length);
IMPORT BOOL WINAPI InternetQueryOptionW(void *handle, DWORD option, void *buffer, DWORD *length);

IMPORT BOOL WINAPI InternetSetCookieA(const char *url, const char *name, const char *data);
IMPORT BOOL WINAPI InternetSetCookieW(const WCHAR *url, const WCHAR *name, const WCHAR *data);
IMPORT DWORD WINAPI InternetSetCookieExA(const char *url, const char *name, const char *data, DWORD flags, DWORD_PTR reserved);
IMPORT DWORD WINAPI InternetSetCookieExW(const WCHAR *url, const WCHAR *name, const WCHAR *data, DWORD flags, DWORD_PTR reserved);
IMPORT BOOL WINAPI InternetGetCookieA(const char *url, const char *name, char *buffer, DWORD *size);
IMPORT BOOL WINAPI InternetGetCookieW(const WCHAR *url, const WCHAR *name, WCHAR *buffer, DWORD *size);
IMPORT BOOL WINAPI InternetGetCookieExA(const char *url, const char *name, char *buffer, DWORD *size, DWORD flags, void *reserved);
IMPORT BOOL WINAPI InternetGetCookieExW(const WCHAR *url, const WCHAR *name, WCHAR *buffer, DWORD *size, DWORD flags, void *reserved);
IMPORT BOOL WINAPI InternetTimeToSystemTimeA(const char *text, unsigned short *fields, DWORD reserved);
IMPORT BOOL WINAPI InternetTimeToSystemTimeW(const WCHAR *text, unsigned short *fields, DWORD reserved);

static char text[1024];


#define RESULT(name, call) \
    do {                   \
        SetLastError(MARK); \
        DWORD_PTR value_ = (DWORD_PTR)(call); \
        result(name, value_, GetLastError()); \
    } while (0)

static void *watched;

/* 知らせ: 番号、呼び出し側の値の上下、長さ、渡されたハンドルが親のハンドルか、作った (閉じる) ハンドルがあるか。 */
static void WINAPI told(void *handle, DWORD_PTR context, DWORD status, void *info, DWORD length) {
    add_text("cb=");
    add_number(status);
    add(' ');
    add_number((DWORD)(context >> 32));
    add(' ');
    add_number((DWORD)context);
    add(' ');
    add_number(length);
    add(' ');
    add_number(handle == watched);
    add(' ');
    add_number(info != NULL && *(void **)info != NULL);
    finish();
}

static void result(const char *name, DWORD_PTR value, DWORD error) {
    add_text(name);
    add('=');
    add_number((DWORD)value);
    add_error(error);
    finish();
}

/* 親のハンドルと呼び出し側の値: 大きさ、下の 32 ビット、上の 32 ビット、期待した値と同じか。 */
static void long_option(const char *name, void *handle, DWORD id, DWORD_PTR expected, DWORD room) {
    DWORD_PTR value[2] = {0xeeeeeeeeeeeeeeeeull, 0xeeeeeeeeeeeeeeeeull};
    DWORD size = room;
    SetLastError(MARK);
    BOOL ok = InternetQueryOptionA(handle, id, value, &size);
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    add_error(error);
    if (ok) {
        add_text(" same=");
        add_number(value[0] == expected);
        add_text(" hi=");
        add_number((DWORD)(value[0] >> 32));
    }
    finish();
}

static void shown(const char *name, BOOL ok, DWORD size) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number((DWORD)ok);
    add_text(" n=");
    add_number(size);
    add_error(error);
    if (ok) {
        add_text(" [");
        for (DWORD i = 0; i < size && i < 400; i++) {
            unsigned char ch = (unsigned char)text[i];
            if (ch < 32 || ch > 126) {
                add('<');
                add_number(ch);
                add('>');
            } else {
                add((char)ch);
            }
        }
        add(']');
    }
    finish();
}

/* Cookie と日時の関数を番地の幅が 8 の呼び出しで通す。 */
static void cookies(void) {
    static const char url[] = "http://x64.sake-cookie.test/";
    static const WCHAR wurl[] = L"http://x64.sake-cookie.test/";
    static WCHAR wide[64];
    static unsigned short fields[8];
    RESULT("setcookieA", InternetSetCookieA(url, NULL, "a=1"));
    RESULT("setcookieW", InternetSetCookieW(wurl, L"b", L"2"));
    RESULT("setcookieexA", InternetSetCookieExA(url, NULL, "c=3; HttpOnly", 0x2000, 0));
    RESULT("setcookieexW", InternetSetCookieExW(wurl, NULL, L"d=4", 0, 0));
    DWORD size = sizeof(text);
    RESULT("getcookieA", InternetGetCookieA(url, NULL, text, &size));
    result("getcookieA-size", size, MARK);
    size = 64;
    RESULT("getcookieW", InternetGetCookieW(wurl, NULL, wide, &size));
    result("getcookieW-size", size, MARK);
    size = sizeof(text);
    RESULT("getcookieexA", InternetGetCookieExA(url, NULL, text, &size, 0x2000, NULL));
    result("getcookieexA-size", size, MARK);
    size = 64;
    RESULT("getcookieexW", InternetGetCookieExW(wurl, NULL, wide, &size, 0x2000, NULL));
    result("getcookieexW-size", size, MARK);
    RESULT("timeA", InternetTimeToSystemTimeA("Mon, 5 Feb 2021 6:7:8", fields, 0));
    result("timeA-seconds", fields[6], MARK);
    RESULT("timeW", InternetTimeToSystemTimeW(L"Tue, 9 Mar 2021 1:2:3", fields, 0));
    result("timeW-month", fields[1], MARK);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    void *net = InternetOpenA("agent", 1, NULL, NULL, 0);
    result("openA", net != NULL, GetLastError());
    static const WCHAR wagent[] = {'w', 0};
    void *wide_net = InternetOpenW(wagent, 1, NULL, NULL, 0);
    result("openW", wide_net != NULL, GetLastError());
    static const WCHAR wbare[] = {'x', 0};
    RESULT("openurl-null-handle", InternetOpenUrlA(NULL, "http://127.0.0.1:1/", NULL, 0, 0, 7));
    RESULT("openurl-bad", InternetOpenUrlA(net, "localhost", NULL, 0, 0, 7));
    RESULT("openurlW-bad", InternetOpenUrlW(wide_net, wbare, NULL, 0, 0, 7));

    cookies();

    DWORD_PTR context = 0x123456789abcdef0ull;
    void *connection = InternetConnectA(net, "example.invalid", 8080, NULL, NULL, 3, 0, context);
    result("connectA", connection != NULL, GetLastError());
    static const WCHAR whost[] = {'h', '.', 'i', 'n', 'v', 'a', 'l', 'i', 'd', 0};
    void *wide_connection = InternetConnectW(wide_net, whost, 0, NULL, NULL, 3, 0, 0x100000002ull);
    result("connectW", wide_connection != NULL, GetLastError());

    static const char *accept[] = {"text/html", "image/*", "a/b", NULL};
    void *request = HttpOpenRequestA(connection, "POST", "/p", NULL, "http://ref/", accept, 0x80000000u, 0xfedcba9876543210ull);
    result("requestA", request != NULL, GetLastError());
    static const WCHAR verb[] = {'G', 'E', 'T', 0};
    static const WCHAR one[] = {'x', '/', 'y', 0};
    static const WCHAR two[] = {'z', '/', '*', 0};
    static const WCHAR *waccept[] = {one, two, NULL};
    void *wide_request = HttpOpenRequestW(wide_connection, verb, NULL, NULL, NULL, waccept, 0, 7);
    result("requestW", wide_request != NULL, GetLastError());

    static const WCHAR more[] = {'X', '-', 'W', ':', ' ', '1', 0};
    RESULT("addA", HttpAddRequestHeadersA(request, "X-A: 1", (DWORD)-1, 0x20000000u));
    RESULT("addW", HttpAddRequestHeadersW(wide_request, more, (DWORD)-1, 0x20000000u));

    DWORD size = sizeof(text);
    SetLastError(MARK);
    BOOL ok = HttpQueryInfoA(request, 0x80000016u, text, &size, NULL);
    shown("rawA", ok, size);
    size = sizeof(text);
    SetLastError(MARK);
    ok = HttpQueryInfoW(wide_request, 0x80000016u, text, &size, NULL);
    shown("rawW", ok, size);

    long_option("parent-net", net, 21, 0, 16);
    long_option("parent-connection", connection, 21, (DWORD_PTR)net, 16);
    long_option("parent-request", request, 21, (DWORD_PTR)connection, 8);
    long_option("parent-short", request, 21, (DWORD_PTR)connection, 4);
    long_option("context-connection", connection, 45, context, 16);
    long_option("context-request", request, 45, 0xfedcba9876543210ull, 16);
    long_option("context-wide", wide_connection, 45, 0x100000002ull, 8);
    long_option("context-short", request, 45, 0, 4);

    DWORD timeout = 1500;
    RESULT("setA", InternetSetOptionA(net, 6, &timeout, 4));
    timeout = 2500;
    RESULT("setW", InternetSetOptionW(request, 6, &timeout, 4));
    DWORD got = 0;
    size = sizeof(got);
    RESULT("queryW", InternetQueryOptionW(request, 6, &got, &size));
    result("queryW-value", got, MARK);

    DWORD count = 0xeeeeeeeeu;
    RESULT("send-connection", HttpSendRequestA(connection, NULL, 0, NULL, 0));
    RESULT("read-connection", InternetReadFile(connection, text, 10, &count));
    result("read-count", count, 0);
    count = 0xeeeeeeeeu;
    RESULT("read-null", InternetReadFile(NULL, text, 10, &count));
    result("read-null-count", count, 0);
    count = 0xeeeeeeeeu;
    RESULT("read-session", InternetReadFile(net, text, 10, &count));
    result("read-session-count", count, 0);
    RESULT("available-connection", InternetQueryDataAvailable(connection, &count, 0, 0));

    void *heard = InternetOpenA("heard", 1, NULL, NULL, 0);
    watched = heard;
    result("setcb", (DWORD_PTR)InternetSetStatusCallbackA(heard, told) == 0, 0);
    result("setcb-again", InternetSetStatusCallbackW(heard, told) == told, 0);
    void *noted = InternetConnectA(heard, "127.0.0.1", 80, NULL, NULL, 3, 0, 0x1122334455667788ull);
    result("noted", noted != NULL, 0);
    RESULT("close-noted", InternetCloseHandle(noted));
    RESULT("close-heard", InternetCloseHandle(heard));

    RESULT("close-request", InternetCloseHandle(request));
    RESULT("close-wide-net", InternetCloseHandle(wide_net));
    RESULT("close-closed-child", InternetCloseHandle(wide_request));
    ExitProcess(42);
}
