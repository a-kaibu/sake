/* WebBrowser の部品 (ole32 の CoCreateInstance に渡す Shell.Explorer) を子ウィンドウ RarHtmlClassName へ埋め込むゲストの共通の部分。
 *
 * 呼び出しごとの答え・部品からサイトへの呼び出し・子ウィンドウが受けたメッセージ・できたウィンドウの木を書く。同じ問い合わせ
 * (サイトの QueryInterface の同じ IID) が続くときは一度だけ書く (続く数は部品の版で変わる)。状態の文は機械の言語で変わるので、
 * NULL・空・それ以外だけを、前と変わったときだけ書く (同じ種類を何度知らせるかは、読み込みと通信の時刻で変わる)。IME の設定で変わる WM_IME_NOTIFY は書かない。 */
#ifndef SAKE_GUEST_WEBSITE_H
#define SAKE_GUEST_WEBSITE_H

#include "out.h"
#include "user.h"

/* COM の決めた引数の並びを持つ手続きは、受けても使わない引数を持つ。 */
#pragma clang diagnostic ignored "-Wunused-parameter"

typedef long HRESULT;
typedef unsigned short WCHAR;
typedef struct {
    DWORD words[4];
} GUID;
typedef void *COM;

IMPORT HRESULT WINAPI CLSIDFromString(const WCHAR *text, GUID *clsid);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *aggregate, DWORD context, const GUID *iid, COM *made);
IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, BOOL release, COM *stream);
IMPORT HRESULT WINAPI OleInitialize(LPVOID reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT HANDLE WINAPI GlobalAlloc(UINT flags, SIZE_T size);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ScreenToClient(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int size);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

/* 支援技術の道具が外から送るので書かない。 */
#define WM_GETOBJECT 0x003Du
#define WM_IME_NOTIFY 0x0282u
#define WS_CHILD 0x40000000u
#define WS_CAPTION 0x00C00000u
#define GW_HWNDNEXT 2u
#define GW_CHILD 5u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define IDC_ARROW ((LPCSTR)32512)
#define S_OK 0
#define E_NOTIMPL ((HRESULT)0x80004001u)
#define E_NOINTERFACE ((HRESULT)0x80004002u)
#define E_POINTER ((HRESULT)0x80004003u)
#define CX 461
#define CY 198

static const GUID IID_UNKNOWN = {{0x00000000, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_DISPATCH = {{0x00020400, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_OLE_OBJECT = {{0x00000112, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_IN_PLACE_OBJECT = {{0x00000113, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_IN_PLACE_FRAME = {{0x00000116, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_CLIENT_SITE = {{0x00000118, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_IN_PLACE_SITE = {{0x00000119, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_PERSIST_STREAM_INIT = {{0x7FD52380, 0x101B4E07, 0x00082DAE, 0x13C72E2B}};
static const GUID IID_WEB_BROWSER2 = {{0xD30C1661, 0x11D0CDAF, 0xC0003E8A, 0x6EE2C94F}};

static HWND parent_window;
static HWND child_window;
static COM browser;
static BOOL listening;
/* 子ウィンドウが消えるときに、部品を閉じて放すか (閉じないゲストは部品の側が子ウィンドウの消滅を受ける)。 */
static BOOL closing;

/* 仮想関数表 slot 番目を呼ぶ。 */
#define SLOT(object, slot) ((*(void ***)(object))[slot])
typedef HRESULT(WINAPI *CALL0)(COM);
typedef HRESULT(WINAPI *CALL1)(COM, DWORD);
typedef HRESULT(WINAPI *CALL2)(COM, DWORD, DWORD);
typedef HRESULT(WINAPI *CALL5)(COM, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *CALL6)(COM, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

static void put_guid(const GUID *id) {
    int i;
    for (i = 0; i < 4; i++) {
        put(i == 0 ? " " : ",");
        put_hex(id->words[i]);
    }
}

static BOOL same(const GUID *a, const GUID *b) {
    return a->words[0] == b->words[0] && a->words[1] == b->words[1] && a->words[2] == b->words[2] && a->words[3] == b->words[3];
}

/* 最後に書いた行がサイトの QueryInterface なら、その IID。 */
static GUID asked;
static BOOL asking;

static void callback(const char *name) {
    asking = FALSE;
    put("    site ");
    put(name);
}

static void ended(void) {
    put("\r\n");
}

/* サイトの四つの面。数えは部品の持ち方で変わるので書かない。 */
static struct {
    void *const *table;
} site[4];
static LONG count = 1;

static HRESULT WINAPI site_query(COM self, const GUID *iid, COM *got) {
    if (!asking || !same(&asked, iid)) {
        callback("QueryInterface");
        put_guid(iid);
        ended();
        asked = *iid;
        asking = TRUE;
    }
    if (got == NULL) {
        return E_POINTER;
    }
    if (same(iid, &IID_CLIENT_SITE) || same(iid, &IID_UNKNOWN)) {
        *got = &site[0];
    } else if (same(iid, &IID_IN_PLACE_SITE)) {
        *got = &site[1];
    } else if (same(iid, &IID_IN_PLACE_FRAME)) {
        *got = &site[2];
    } else if (same(iid, &IID_DISPATCH)) {
        *got = &site[3];
    } else {
        *got = NULL;
        return E_NOINTERFACE;
    }
    count++;
    return S_OK;
}
static LONG WINAPI site_addref(COM self) { return ++count; }
static LONG WINAPI site_release(COM self) { return --count; }

#define REPLY0(name, answer) \
    static HRESULT WINAPI name(COM self) { callback(#name); ended(); return answer; }
#define REPLY1(name, answer) \
    static HRESULT WINAPI name(COM self, DWORD a) { callback(#name); ended(); return answer; }
#define REPLY1V(name, answer) \
    static HRESULT WINAPI name(COM self, DWORD a) { callback(#name); put(" "); put_hex(a); ended(); return answer; }
#define REPLY2(name, answer) \
    static HRESULT WINAPI name(COM self, DWORD a, DWORD b) { callback(#name); ended(); return answer; }
#define REPLY3(name, answer) \
    static HRESULT WINAPI name(COM self, DWORD a, DWORD b, DWORD c) { callback(#name); ended(); return answer; }

REPLY0(client_SaveObject, E_NOTIMPL)
REPLY3(client_GetMoniker, E_NOTIMPL)
static HRESULT WINAPI client_GetContainer(COM self, COM *got) {
    callback("client_GetContainer");
    ended();
    *got = NULL;
    return E_NOINTERFACE;
}
REPLY0(client_ShowObject, S_OK)
REPLY1V(client_OnShowWindow, S_OK)
REPLY0(client_RequestNewObjectLayout, E_NOTIMPL)

static HRESULT WINAPI place_GetWindow(COM self, HWND *got) {
    callback("GetWindow");
    ended();
    *got = child_window;
    return IsWindow(child_window) ? S_OK : 1;
}
REPLY1V(place_ContextSensitiveHelp, E_NOTIMPL)
REPLY0(place_CanInPlaceActivate, S_OK)
REPLY0(place_OnInPlaceActivate, S_OK)
REPLY0(place_OnUIActivate, S_OK)
typedef struct {
    UINT cb;
    BOOL mdi;
    HWND frame;
    HANDLE accelerators;
    UINT entries;
} FRAMEINFO;
static HRESULT WINAPI place_GetWindowContext(COM self, COM *frame, COM *document, RECT *position, RECT *clip, FRAMEINFO *info) {
    callback("place_GetWindowContext");
    line(" cb", info->cb);
    *frame = &site[2];
    count++;
    *document = NULL;
    GetClientRect(child_window, position);
    GetClientRect(child_window, clip);
    info->cb = 0x14;
    info->mdi = FALSE;
    info->frame = child_window;
    info->accelerators = NULL;
    info->entries = 0;
    return S_OK;
}
REPLY2(place_Scroll, E_NOTIMPL)
REPLY1V(place_OnUIDeactivate, E_NOTIMPL)
REPLY0(place_OnInPlaceDeactivate, S_OK)
REPLY0(place_DiscardUndoState, E_NOTIMPL)
REPLY0(place_DeactivateAndUndo, E_NOTIMPL)
static HRESULT WINAPI place_OnPosRectChange(COM self, const RECT *rect) {
    callback("place_OnPosRectChange ");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
    ended();
    return S_OK;
}

REPLY1(frame_GetBorder, E_NOTIMPL)
REPLY1(frame_RequestBorderSpace, E_NOTIMPL)
REPLY1(frame_SetBorderSpace, E_NOTIMPL)
static HRESULT WINAPI frame_SetActiveObject(COM self, COM object, const WCHAR *name) {
    callback("frame_SetActiveObject object=");
    put_hex((DWORD)(object != NULL));
    put(" name=");
    put_hex((DWORD)(name != NULL));
    ended();
    return E_NOTIMPL;
}
REPLY2(frame_InsertMenus, E_NOTIMPL)
REPLY3(frame_SetMenu, E_NOTIMPL)
REPLY1(frame_RemoveMenus, E_NOTIMPL)
static HRESULT WINAPI frame_SetStatusText(COM self, const WCHAR *text) {
    static const char *said;
    const char *kind = text == NULL ? "frame_SetStatusText null" : *text == 0 ? "frame_SetStatusText empty" : "frame_SetStatusText text";
    if (said != kind) {
        said = kind;
        callback(kind);
        ended();
    }
    return S_OK;
}
REPLY1V(frame_EnableModeless, E_NOTIMPL)
REPLY2(frame_TranslateAccelerator, S_OK)

REPLY1(dispatch_GetTypeInfoCount, E_NOTIMPL)
REPLY3(dispatch_GetTypeInfo, E_NOTIMPL)
static HRESULT WINAPI dispatch_GetIDsOfNames(COM self, const GUID *iid, WCHAR **names, UINT n, DWORD locale, LONG *ids) {
    callback("dispatch_GetIDsOfNames");
    ended();
    *ids = -1;
    return (HRESULT)0x80020006u;
}
static HRESULT WINAPI dispatch_Invoke(COM self, LONG id, const GUID *iid, DWORD locale, unsigned short flags, void *params,
                                      void *result, void *exception, UINT *argument) {
    callback("dispatch_Invoke ");
    put_hex((DWORD)id);
    put(" flags=");
    put_hex(flags);
    ended();
    return (HRESULT)0x80020003u;
}

static void *const CLIENT_TABLE[] = {site_query, site_addref, site_release, client_SaveObject, client_GetMoniker,
                                     client_GetContainer, client_ShowObject, client_OnShowWindow, client_RequestNewObjectLayout};
static void *const PLACE_TABLE[] = {site_query, site_addref, site_release, place_GetWindow, place_ContextSensitiveHelp,
                                    place_CanInPlaceActivate, place_OnInPlaceActivate, place_OnUIActivate, place_GetWindowContext,
                                    place_Scroll, place_OnUIDeactivate, place_OnInPlaceDeactivate, place_DiscardUndoState,
                                    place_DeactivateAndUndo, place_OnPosRectChange};
static void *const FRAME_TABLE[] = {site_query, site_addref, site_release, place_GetWindow, place_ContextSensitiveHelp,
                                    frame_GetBorder, frame_RequestBorderSpace, frame_SetBorderSpace, frame_SetActiveObject,
                                    frame_InsertMenus, frame_SetMenu, frame_RemoveMenus, frame_SetStatusText,
                                    frame_EnableModeless, frame_TranslateAccelerator};
static void *const DISPATCH_TABLE[] = {site_query, site_addref, site_release, dispatch_GetTypeInfoCount, dispatch_GetTypeInfo,
                                       dispatch_GetIDsOfNames, dispatch_Invoke};

static void tree(HWND hwnd, HWND above, int depth) {
    char name[128];
    RECT rect;
    POINT corner;
    HWND inner;
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
    GetClassNameA(hwnd, name, sizeof name);
    GetWindowRect(hwnd, &rect);
    corner.x = rect.left;
    corner.y = rect.top;
    ScreenToClient(above, &corner);
    put(name);
    put(" style=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put(" ex=");
    put_hex((DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    if (hwnd != parent_window) {
        put(" at ");
        put_hex((DWORD)corner.x);
        put(",");
        put_hex((DWORD)corner.y);
        put(" size ");
        put_hex((DWORD)(rect.right - rect.left));
        put(",");
        put_hex((DWORD)(rect.bottom - rect.top));
    }
    if (hwnd == GetFocus()) {
        put(" focus");
    }
    put("\r\n");
    for (inner = GetWindow(hwnd, GW_CHILD); inner != NULL; inner = GetWindow(inner, GW_HWNDNEXT)) {
        tree(inner, hwnd, depth + 1);
    }
}

static void stage(const char *name, HRESULT got) {
    asking = FALSE;
    put(name);
    put("=");
    put_hex((DWORD)got);
    put("\r\n");
}

static void windows(const char *name) {
    asking = FALSE;
    put("tree ");
    put(name);
    put("\r\n");
    tree(parent_window, parent_window, 1);
}

static COM query(COM object, const GUID *iid, const char *name) {
    COM got = NULL;
    stage(name, ((CALL2)SLOT(object, 0))(object, (DWORD)iid, (DWORD)&got));
    return got;
}

static void release(COM object) { ((CALL0)SLOT(object, 2))(object); }

static void pump_one(void) {
    MSG msg;
    if (PeekMessageA(&msg, NULL, 0, 0, PM_NOREMOVE)) {
        GetMessageA(&msg, NULL, 0, 0);
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}

/* `milliseconds` の間、届いたメッセージを扱う。 */
static inline void pump(DWORD milliseconds) {
    DWORD started = GetTickCount();
    while (GetTickCount() - started < milliseconds) {
        pump_one();
        Sleep(1);
    }
}

static const char HTML[] =
    "\xEF\xBB\xBF<style>body{font-family:\"Arial\";font-size:12;}</style><html><head><meta http-equiv=\"content-type\" "
    "content=\"text/html; charset=utf-8\"></head>選択したフォルダに「いたずら体験版2」フォルダが作成され、その中に解凍されます\r\n</html>";

static void embed(void) {
    static const RECT NOWHERE;
    GUID clsid;
    COM object, stream, document;
    DWORD started, i;
    HRESULT got;
    char *memory;
    stage("clsid", CLSIDFromString(L"Shell.Explorer", &clsid));
    stage("create", CoCreateInstance(&clsid, NULL, 5, &IID_UNKNOWN, &browser));
    object = query(browser, &IID_OLE_OBJECT, "ole.object");
    stage("set.site", ((CALL1)SLOT(object, 3))(object, (DWORD)&site[0]));
    release(object);
    object = query(browser, &IID_PERSIST_STREAM_INIT, "persist");
    if (object != NULL) {
        stage("init.new", ((CALL0)SLOT(object, 8))(object));
        release(object);
    }
    object = query(browser, &IID_OLE_OBJECT, "ole.object");
    stage("verb.inplace", ((CALL6)SLOT(object, 11))(object, (DWORD)-5, 0, (DWORD)&site[0], 0, (DWORD)child_window, (DWORD)&NOWHERE));
    windows("inplace");
    stage("verb.show", ((CALL6)SLOT(object, 11))(object, (DWORD)-1, 0, (DWORD)&site[0], 0, (DWORD)child_window, (DWORD)&NOWHERE));
    windows("show");
    release(object);
    object = query(browser, &IID_OLE_OBJECT, "ole.object");
    stage("verb.uiactivate", ((CALL6)SLOT(object, 11))(object, (DWORD)-4, 0, (DWORD)&site[0], 0, (DWORD)child_window, (DWORD)&NOWHERE));
    windows("uiactivate");
    release(object);
    object = query(browser, &IID_WEB_BROWSER2, "browser2");
    stage("offline", ((CALL1)SLOT(object, 58))(object, 1));
    document = (COM)0xAAAAAAAAu;
    stage("document.before", ((CALL1)SLOT(object, 18))(object, (DWORD)&document));
    line("document.before.null", (DWORD)(document == NULL));
    stage("navigate", ((CALL5)SLOT(object, 11))(object, (DWORD)L"about:blank", 0, 0, 0, 0));
    windows("navigate");
    document = NULL;
    stage("document.at.once", ((CALL1)SLOT(object, 18))(object, (DWORD)&document));
    line("document.at.once.null", (DWORD)(document == NULL));
    started = GetTickCount();
    while (document == NULL && GetTickCount() - started < 10000) {
        pump_one();
        got = ((CALL1)SLOT(object, 18))(object, (DWORD)&document);
        if (got != S_OK) {
            stage("document.failed", got);
            break;
        }
    }
    line("document.null", (DWORD)(document == NULL));
    windows("document");
    memory = GlobalAlloc(0x40, sizeof HTML);
    for (i = 0; i < sizeof HTML; i++) {
        memory[i] = HTML[i];
    }
    stage("stream", CreateStreamOnHGlobal(memory, TRUE, &stream));
    if (document != NULL) {
        COM persist = query(document, &IID_PERSIST_STREAM_INIT, "document.persist");
        stage("document.init.new", ((CALL0)SLOT(persist, 8))(persist));
        stage("document.load", ((CALL1)SLOT(persist, 5))(persist, (DWORD)stream));
        release(persist);
    }
    release(stream);
    release(object);
    windows("loaded");
}

/* 部品を閉じてサイトを外し、放す。体験版が子ウィンドウの WM_DESTROY で呼ぶ順。 */
static void close_browser(void) {
    COM object = query(browser, &IID_OLE_OBJECT, "close.object");
    stage("close", ((CALL1)SLOT(object, 6))(object, 1));
    windows("closed");
    stage("clear.site", ((CALL1)SLOT(object, 3))(object, 0));
    release(object);
    object = query(browser, &IID_IN_PLACE_OBJECT, "close.place");
    stage("ui.deactivate", ((CALL0)SLOT(object, 6))(object));
    stage("inplace.deactivate", ((CALL0)SLOT(object, 5))(object));
    release(object);
    windows("deactivated");
    line("browser.left", (DWORD)((CALL0)SLOT(browser, 2))(browser));
    windows("released");
    browser = NULL;
}

static LRESULT WINAPI child_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg < 0xC000u && msg != WM_GETOBJECT && msg != WM_IME_NOTIFY && listening) {
        asking = FALSE;
        put("  message ");
        put_hex(msg);
        if (wparam <= 0xFFFFu) {
            put(" ");
            put_hex(wparam);
        } else {
            put(IsWindow((HWND)wparam) ? " window" : " other");
        }
        put(" ");
        if ((DWORD)lparam <= 0xFFFFu || msg == WM_SIZE || msg == WM_MOVE) {
            put_hex((DWORD)lparam);
        } else {
            put("other");
        }
        put("\r\n");
    }
    if (msg == WM_CREATE) {
        child_window = hwnd;
        embed();
    } else if (msg == WM_SIZE) {
        COM object = query(browser, &IID_IN_PLACE_OBJECT, "size.object");
        RECT rect;
        rect.left = 0;
        rect.top = 0;
        rect.right = (LONG)(lparam & 0xFFFF);
        rect.bottom = (LONG)(lparam >> 16);
        stage("size.rects", ((CALL2)SLOT(object, 7))(object, (DWORD)&rect, (DWORD)&rect));
        release(object);
    } else if (msg == WM_DESTROY && closing) {
        close_browser();
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void classes(void) {
    WNDCLASSA wc;
    wc.style = 0x828;
    wc.proc = child_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, IDC_ARROW);
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "RarHtmlClassName";
    RegisterClassA(&wc);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.background = (HBRUSH)16;
    wc.class_name = "SakeWebParent";
    RegisterClassA(&wc);
}

/* 部品を埋め込む子ウィンドウを作る。 */
static void place(void) {
    child_window = CreateWindowExA(0, "RarHtmlClassName", NULL, WS_CHILD, 0x84 - 100, 0xE, CX, CY, parent_window, NULL,
                                   GetModuleHandleA(NULL), NULL);
    line("child", (DWORD)(child_window != NULL));
}

/* サイトの四つの面と、OLE とウィンドウのクラスを用意する。 */
static void prepare(void) {
    site[0].table = CLIENT_TABLE;
    site[1].table = PLACE_TABLE;
    site[2].table = FRAME_TABLE;
    site[3].table = DISPATCH_TABLE;
    stage("ole", OleInitialize(NULL));
    classes();
}

/* 隠れた親と、部品を埋め込んだ子ウィンドウを作る。 */
static inline void host(void) {
    prepare();
    parent_window = CreateWindowExA(0, "SakeWebParent", "webhost", WS_POPUP | WS_CAPTION, 60, 60, 520, 340, NULL, NULL,
                                    GetModuleHandleA(NULL), NULL);
    listening = TRUE;
    place();
}

#endif
