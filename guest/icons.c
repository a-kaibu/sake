/*
 * システムのアイコンとカーソルの縦断シナリオ (user32 の LoadIconA・LoadCursorA と、それらの DestroyIcon・
 * DestroyCursor)。吉里吉里2 (VCL の Graphics と Forms の初期化) は LoadIconA(NULL, IDI_APPLICATION) と
 * LoadCursorA(NULL, IDC_*) でシステムのアイコンとカーソルを取る。
 *
 * - LoadIconA(NULL, 番号) を番号 0・1・32511 から 32519・32640・0xFFFF で: NULL か、最後のエラー、二度目も同じ
 *   ハンドルか、前の番号と同じハンドルか。
 * - LoadCursorA(NULL, 番号) を番号 0・1・32511 から 32517・32631・32640 から 32652・32671・32672・0xFFFF で同じく。
 *   IDC_ARROW が始めの GetCursor と同じか、アイコンのハンドルと重なるか。
 * - LoadIconA・LoadCursorA(このモジュール, 番号 1) (リソースが無い)。
 * - システムのアイコンとカーソルの DestroyIcon・DestroyCursor と、その後の LoadIconA・LoadCursorA。
 *
 * ハンドルの数値は書かず、NULL か、どのハンドルと同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef void *HICON;

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT BOOL WINAPI DestroyCursor(HCURSOR cursor);
IMPORT HCURSOR WINAPI GetCursor(void);

#define MARK 1234u
#define LOADED 64

static void *seen[LOADED];
static DWORD seen_ids[LOADED];
static int seen_count;

/* 前に読んだハンドルのうち同じものの番号 (無ければ 0xFFFFFFFF)。 */
static DWORD same_as(void *handle) {
    int i;
    for (i = 0; i < seen_count; i++) {
        if (seen[i] == handle) {
            return seen_ids[i];
        }
    }
    return 0xFFFFFFFFu;
}

static void remember(void *handle, DWORD id) {
    if (handle != NULL && seen_count < LOADED && same_as(handle) == 0xFFFFFFFFu) {
        seen[seen_count] = handle;
        seen_ids[seen_count] = id;
        seen_count++;
    }
}

static void loaded(const char *kind, DWORD id, void *first, void *second, DWORD error) {
    put(kind);
    put(".");
    put_hex(id);
    put("=");
    put_hex(first != NULL);
    put(" error=");
    put_hex(error);
    put(" again=");
    put_hex(first == second);
    put(" same_as=");
    put_hex(first == NULL ? 0xFFFFFFFFu : same_as(first));
    put("\r\n");
}

static void icon(DWORD id) {
    HICON first;
    HICON second;
    DWORD error;
    SetLastError(MARK);
    first = LoadIconA(NULL, (LPCSTR)id);
    error = GetLastError();
    second = LoadIconA(NULL, (LPCSTR)id);
    loaded("icon", id, first, second, error);
    remember(first, id);
}

static void cursor(DWORD id) {
    HCURSOR first;
    HCURSOR second;
    DWORD error;
    SetLastError(MARK);
    first = LoadCursorA(NULL, (LPCSTR)id);
    error = GetLastError();
    second = LoadCursorA(NULL, (LPCSTR)id);
    loaded("cursor", id, first, second, error);
    remember(first, 0x10000u | id);
}

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD id;
    HCURSOR start;
    HICON application;
    HCURSOR arrow;
    HINSTANCE self;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start = GetCursor();
    icon(0);
    icon(1);
    for (id = 32511; id <= 32519; id++) {
        icon(id);
    }
    icon(32640);
    icon(0xFFFF);
    cursor(0);
    cursor(1);
    for (id = 32511; id <= 32517; id++) {
        cursor(id);
    }
    cursor(32631);
    for (id = 32640; id <= 32652; id++) {
        cursor(id);
    }
    cursor(32671);
    cursor(32672);
    cursor(0xFFFF);
    arrow = LoadCursorA(NULL, (LPCSTR)32512);
    line("arrow_is_start", arrow == start);

    self = GetModuleHandleA(NULL);
    SetLastError(MARK);
    result("own.icon", LoadIconA(self, (LPCSTR)1) != NULL);
    SetLastError(MARK);
    result("own.cursor", LoadCursorA(self, (LPCSTR)1) != NULL);

    application = LoadIconA(NULL, (LPCSTR)32512);
    SetLastError(MARK);
    result("destroy.icon", DestroyIcon(application));
    SetLastError(MARK);
    result("after.icon.same", LoadIconA(NULL, (LPCSTR)32512) == application);
    SetLastError(MARK);
    result("destroy.cursor", DestroyCursor(arrow));
    SetLastError(MARK);
    result("after.cursor.same", LoadCursorA(NULL, (LPCSTR)32512) == arrow);
    SetLastError(MARK);
    result("destroy.icon.null", DestroyIcon(NULL));
    put("icons: exit\r\n");
    ExitProcess(42);
}
