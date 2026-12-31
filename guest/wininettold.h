/* wininet の状態の知らせを書くゲストの共通の部分: 関数の型、ハンドルの番号、手続き、要求の操作。 */
#ifndef SAKE_GUEST_WININETTOLD_H
#define SAKE_GUEST_WININETTOLD_H
#include "httpserver.h"

#define RELOAD 0x80000000u
#define NO_COOKIES 0x00080000u

IMPORT void WINAPI Sleep(DWORD milliseconds);

typedef void(WINAPI *Status)(void *handle, DWORD context, DWORD status, void *info, DWORD length);
typedef void *(WINAPI *Open)(const void *agent, DWORD type, const void *proxy, const void *bypass, DWORD flags);
typedef void *(WINAPI *Connect)(void *net, const void *host, DWORD port, const void *user, const void *password, DWORD service, DWORD flags, DWORD context);
typedef void *(WINAPI *Request)(void *connection, const char *verb, const char *path, const char *version, const char *referrer, const char **accept, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Send_)(void *request, const char *headers, DWORD length, const char *body, DWORD body_length);
typedef BOOL(WINAPI *Read)(void *request, void *buffer, DWORD length, DWORD *count);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef Status(WINAPI *Set)(void *handle, Status callback);

static Open internet_open;
static Connect internet_connect;
static Request open_request;
static Send_ send_request;
static Read read_file;
static OpenUrl open_url;
static Shut shut;
static Set set_status;
static void *net;
static void *host;
static char text[1024];

/* 現れた順にハンドルに番号を付ける。 */
static void *seen[64];
static DWORD seen_used;
static int wide_strings;

/* 手続きが書き足すもの (行の終わりの前) と、書いた後にすること。 */
static void told_more(void *handle, DWORD status, void *info);
static void told_done(DWORD status);

/* 閉じた番号は次のハンドルに使う (Windows は閉じたハンドルの値を使い回す)。 */
static void name(void *handle) {
    DWORD i = 0;
    while (i < seen_used && seen[i] != handle) {
        i++;
    }
    if (i == seen_used) {
        i = 0;
        while (i < seen_used && seen[i] != NULL) {
            i++;
        }
        if (i == seen_used && seen_used < 64) {
            seen_used++;
        }
        seen[i] = handle;
    }
    add('h');
    add_number(i + 1);
}

static void forget(void *handle) {
    for (DWORD i = 0; i < seen_used; i++) {
        if (seen[i] == handle) {
            seen[i] = NULL;
        }
    }
}

/* 知らせの中身: ハンドル (60・70)、数 (31・41・320・321・327)、文字 (10・11・20・21・110)。 */
/* InternetOpenUrl が作る接続は、URL のハンドルを閉じると一緒に閉じる。 */
static void *made_under;

static inline BOOL close_handle(void *handle) {
    BOOL closed = shut(handle);
    DWORD error = GetLastError();
    forget(handle);
    SetLastError(error);
    return closed;
}

static void WINAPI told(void *handle, DWORD context, DWORD status, void *info, DWORD length) {
    if (status == 60) {
        made_under = handle;
    }
    add_text("  cb=");
    add_number(status);
    add(' ');
    name(handle);
    add_text(" context=");
    add_number(context);
    add_text(" length=");
    add_number(length);
    if (info != NULL && length != 0 && status != 100) {
        add(' ');
        if (status == 60 || status == 70) {
            name(*(void **)info);
        } else if (status == 10 || status == 11 || status == 20 || status == 21 || status == 110) {
            add_bytes((const char *)info, wide_strings && (status == 10 || status == 110) ? length * 2 : length);
        } else {
            for (DWORD i = 0; i < length / 4; i++) {
                add_number(((const DWORD *)info)[i]);
                add(',');
            }
        }
    }
    told_more(handle, status, info);
    finish();
    if (status == 70) {
        forget(handle);
    }
    told_done(status);
}

static inline void label(const char *what) {
    add_text("== ");
    add_text(what);
    finish();
    received_used = 0;
}

/* 呼び出しの結果と最後のエラー。 */
static inline void result(const char *what, DWORD value) {
    DWORD error = GetLastError();
    add_text(what);
    add('=');
    add_number(value);
    add_error(value != 0 ? MARK : error);
    finish();
}

static inline void drain(void *request) {
    add_text("body=");
    finish();
    for (;;) {
        DWORD count = 0;
        if (!read_file(request, text, 1024, &count) || count == 0) {
            break;
        }
        add_bytes(text, count);
        finish();
    }
}

static inline void *request_on(void *connection, const char *verb, const char *path, DWORD flag, DWORD context) {
    SetLastError(MARK);
    void *request = open_request(connection, verb, path, NULL, NULL, NULL, flag, context);
    result("request", request != NULL);
    return request;
}

/* 送れたら本文を読み切る。 */
static inline void send_and_drain(void *request, const char *body) {
    SetLastError(MARK);
    BOOL sent = send_request(request, NULL, 0, body, body != NULL ? length(body) : 0);
    result("send", (DWORD)sent);
    if (sent) {
        drain(request);
    }
}

/* 要求を作り、送り、本文を読み切って閉じる。 */
static inline void exchange(const char *what, void *connection, const char *verb, const char *path, DWORD flag, const char *body) {
    label(what);
    void *request = request_on(connection, verb, path, flag, 0x22);
    send_and_drain(request, body);
    close_handle(request);
}

static inline void load_wininet(HMODULE web) {
    internet_open = (Open)proc(web, "InternetOpenA");
    internet_connect = (Connect)proc(web, "InternetConnectA");
    open_request = (Request)proc(web, "HttpOpenRequestA");
    send_request = (Send_)proc(web, "HttpSendRequestA");
    read_file = (Read)proc(web, "InternetReadFile");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    shut = (Shut)proc(web, "InternetCloseHandle");
    set_status = (Set)proc(web, "InternetSetStatusCallbackA");
}

#endif
