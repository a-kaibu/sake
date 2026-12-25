/*
 * sake の ieframe.dll (guest/crt/sakeweb.def): IE の WebBrowser の部品 (CLSID Shell.Explorer) の COM の口を、ゲストの中で動く C で作る。
 * HTML は解釈も描画もせず、部品のウィンドウと文書のバイト列を互換層 (モジュール sakeuser32 の PageOpen・PageLoad・PageClose) へ
 * 渡す。描くのはランタイムの側 (ブラウザなど、crates/sake/src/host/page.rs) である。
 *
 * サイト (埋め込む側) の呼び出しの順・部品のウィンドウの様式と大きさ・答えは、Windows 実機 (guest/webhost.golden・guest/webclose.golden) で測った
 * とおりにする。部品がサイトに尋ねるインターフェイスを、体験版と同じくサイトが持たないと答えた (E_NOINTERFACE) 道だけを測ったので、
 * 持つと答えたら止まる。同じ問い合わせが続くときは一度だけ尋ねる (続く数は部品の版で変わる)。
 *
 * 文書を持った部品は、実機と同じく自分の内側の参照を閉じた後も持ち続けるので、サイトが放しても消えない。
 *
 * 証明 (guest/crt/proofs/sakeweb.c、CBMC) はこのファイルを SAKE_PROOF を定義して取り込み、他の DLL と互換層の口を自分で置く。
 *
 * 部品と文書は一つのブロックに置き、口ごとの面 (Face) は先頭の語が仮想関数の表、次の語が持ち主を指す。
 */

typedef unsigned int DWORD;
typedef unsigned int UINT;
typedef int BOOL;
typedef int LONG;
typedef int HRESULT;
typedef unsigned short WCHAR;
typedef unsigned short WORD;
typedef void *HWND;
typedef void *HANDLE;
typedef const char *LPCSTR;

#define WINAPI __stdcall
#ifdef SAKE_PROOF
#define IMPORT
#else
#define IMPORT __declspec(dllimport)
#endif
#define NULL ((void *)0)
#define TRUE 1
#define FALSE 0

typedef struct {
    DWORD words[4];
} GUID;

typedef struct {
    LONG left;
    LONG top;
    LONG right;
    LONG bottom;
} RECT;

typedef HRESULT(WINAPI *WNDPROC)(HWND, UINT, DWORD, DWORD);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    LPCSTR menu_name;
    LPCSTR class_name;
} WNDCLASSA;

IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);
IMPORT void WINAPI PageOpen(HWND view);
IMPORT BOOL WINAPI PageLoad(HWND view, void *stream);
IMPORT void WINAPI PageClose(HWND view);

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, UINT size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *block);

IMPORT WORD WINAPI RegisterClassA(const WNDCLASSA *wc);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex_style, LPCSTR class_name, LPCSTR name, DWORD style, int x, int y, int cx, int cy,
                                   HWND parent, HANDLE menu, HANDLE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, DWORD wparam, DWORD lparam);
IMPORT HRESULT WINAPI DefWindowProcA(HWND hwnd, UINT msg, DWORD wparam, DWORD lparam);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);

#define S_OK 0
#define S_FALSE 1
#define E_POINTER ((HRESULT)0x80004003u)
#define E_INVALIDARG ((HRESULT)0x80070057u)
#define E_OUTOFMEMORY ((HRESULT)0x8007000Eu)
#define HEAP_ZERO_MEMORY 8u

#define WM_DESTROY 2u
#define WM_SETFOCUS 7u
#define WM_KILLFOCUS 8u
#define WM_PAINT 0xFu
#define WM_USER 0x400u
#define GWL_USERDATA (-21)

/* 部品のウィンドウの様式 (WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_TABSTOP、webhost.golden の tree)。 */
#define VIEW_STYLE 0x56010000u
/* 文書のウィンドウの様式 (WS_TABSTOP が無い)。 */
#define SERVER_STYLE 0x56000000u
/* 文書を替えた後の知らせを、メッセージを取り出した所で出すための印。 */
#define WM_LOADED (WM_USER + 1u)

/* IOleObject::DoVerb の動詞。 */
#define OLEIVERB_SHOW (-1)
#define OLEIVERB_UIACTIVATE (-4)
#define OLEIVERB_INPLACEACTIVATE (-5)

/* IOleObject::Close の、保存しない閉じ方。 */
#define OLECLOSE_NOSAVE 1u

/* 文書を持った部品が自分の内側で持ち、閉じても放さない参照の数 (webclose.golden の browser.left)。 */
#define KEPT_REFERENCES 8

/* 周りの性質の番号 (IDispatch::Invoke)。 */
#define AMBIENT_OFFLINE (-5501)
#define AMBIENT_SILENT (-5502)
#define AMBIENT_USERMODE (-709)
#define AMBIENT_DOWNLOAD (-5512)
#define AMBIENT_AGENT (-5513)
#define DISPATCH_PROPERTYGET 2u

static const GUID IID_UNKNOWN = {{0x00000000, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_NULL_ID = {{0, 0, 0, 0}};
static const GUID IID_DISPATCH = {{0x00020400, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_OLE_OBJECT = {{0x00000112, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_IN_PLACE_OBJECT = {{0x00000113, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_IN_PLACE_SITE = {{0x00000119, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_PERSIST_STREAM_INIT = {{0x7FD52380, 0x101B4E07, 0x00082DAE, 0x13C72E2B}};
static const GUID IID_WEB_BROWSER2 = {{0xD30C1661, 0x11D0CDAF, 0xC0003E8A, 0x6EE2C94F}};

/* 部品がサイトに持つかを尋ねるインターフェイス (webhost.golden の site QueryInterface)。 */
static const GUID IID_SERVICE_PROVIDER = {{0x6D5140C1, 0x11CE7436, 0xAA003480, 0xFA096000}};
static const GUID IID_COMMAND_TARGET = {{0xB722BCCB, 0x101B4E68, 0xAA00BCA2, 0x70474000}};
static const GUID IID_CONTROL_SITE = {{0xB196B289, 0x101ABAB4, 0xAA009CB6, 0x071D3400}};
static const GUID IID_DOC_HOST_UI = {{0xBD3F23C0, 0x11CFD43E, 0xAA003B89, 0x1ACEBD00}};
static const GUID IID_DOC_HOST_UI2 = {{0x3050F6D0, 0x11CF98B5, 0xAA0082BB, 0x0BCEBD00}};
static const GUID IID_DOC_HOST_SHOW_UI = {{0xC4D244B0, 0x11CFD43E, 0xAA003B89, 0x1ACEBD00}};
static const GUID IID_PROPERTY_NOTIFY = {{0x9C2CAD80, 0x11CF3424, 0xAA0070B6, 0xD8D64C00}};
static const GUID IID_DOCUMENT_SITE = {{0xB6EA2050, 0x11D1048A, 0xC000B982, 0x2E94B94F}};

/* COM のオブジェクトの仮想関数の呼び出し。 */
typedef void *const *VTABLE;
typedef struct {
    VTABLE table;
} *COM;
#define SLOT(object, slot) ((object)->table[slot])
typedef HRESULT(WINAPI *CALL0)(COM);
typedef HRESULT(WINAPI *CALL1)(COM, DWORD);
typedef HRESULT(WINAPI *CALL2)(COM, DWORD, DWORD);
typedef HRESULT(WINAPI *CALL3)(COM, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *CALL5)(COM, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *CALL8)(COM, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

typedef struct Browser Browser;
typedef struct Document Document;

/* 一つの口: 仮想関数の表と持ち主。 */
typedef struct {
    VTABLE table;
    void *owner;
} Face;

struct Browser {
    LONG refs;
    /* IUnknown と IOleObject。 */
    Face ole;
    /* IPersistStreamInit。 */
    Face persist;
    /* IWebBrowser2。 */
    Face web;
    /* IOleInPlaceObject。 */
    Face place;
    /* サイトへ渡す IOleInPlaceActiveObject。 */
    Face active;
    /* 埋め込む側 (IOleClientSite) と、その場で動く間の枠 (IOleInPlaceFrame)。 */
    COM client;
    COM site;
    COM frame;
    /* サイトの IDispatch (周りの性質を尋ねる口。サイトが持たなければ NULL)。 */
    COM dispatch;
    /* 部品の窓 (Shell Embedding)、文書の枠 (Shell DocObject View)、文書 (Internet Explorer_Server)。 */
    HWND view;
    HWND holder;
    HWND server;
    /* 部品の大きさ。 */
    int cx;
    int cy;
    BOOL in_place;
    BOOL ui_active;
    /* IOleObject::Close で閉じた。 */
    BOOL closed;
    /* 見えるまま文書を替え終え、文書のウィンドウをまだ描いていない。 */
    BOOL painting;
    WORD offline;
    Document *document;
};

struct Document {
    LONG refs;
    /* IUnknown。 */
    Face unknown;
    /* IPersistStreamInit。 */
    Face persist;
    /* 部品 (部品が消えたら NULL)。 */
    Browser *browser;
};

/* 実装の無い方法。止まるので戻らず、引数の数が違っても積みは崩れない。 */
static HRESULT WINAPI missing(void *self) {
    (void)self;
    CrtUnsupported("Shell.Explorer", "測った体験版が呼ばない方法");
    return S_OK;
}

static BOOL same(const GUID *a, const GUID *b) {
    return a->words[0] == b->words[0] && a->words[1] == b->words[1] && a->words[2] == b->words[2] && a->words[3] == b->words[3];
}

static DWORD word(const void *pointer) {
    return (DWORD)pointer;
}

/* `object` に `iid` を尋ねる。持たなければ NULL。 */
static COM ask(COM object, const GUID *iid) {
    COM got = NULL;
    HRESULT result = ((CALL2)SLOT(object, 0))(object, word(iid), word(&got));
    return result < 0 ? NULL : got;
}

static void retain(COM object) {
    if (object != NULL) {
        ((CALL0)SLOT(object, 1))(object);
    }
}

/* `*held` の参照を放して NULL にする。 */
static void drop(COM *held) {
    COM object = *held;
    *held = NULL;
    if (object != NULL) {
        ((CALL0)SLOT(object, 2))(object);
    }
}

/* サイトが持たないと答えると測ったインターフェイス `iid` を尋ねる。 */
static void probe(const Browser *browser, const GUID *iid) {
    if (ask(browser->client, iid) != NULL) {
        CrtUnsupported("Shell.Explorer", "測ったサイトが持たないインターフェイスを持つサイト");
    }
}

/*
 * サイトに周りの性質 `id` を尋ねる。性質が決めるのは取り込みとスクリプトの許しと名乗りで、描く側はスクリプトも通信も
 * 許さず、部品は about:blank の他へ行かないので、どの答えでも部品の動きは変わらない。
 */
static void ambient(const Browser *browser, LONG id) {
    /* 引数の無い DISPPARAMS と、答えの VARIANT (VT_EMPTY)。 */
    DWORD params[4] = {0, 0, 0, 0};
    DWORD value[4] = {0, 0, 0, 0};
    HRESULT result;
    if (browser->dispatch == NULL) {
        return;
    }
    result = ((CALL8)SLOT(browser->dispatch, 6))(browser->dispatch, (DWORD)id, word(&IID_NULL_ID), 0, DISPATCH_PROPERTYGET, word(params), word(value), 0, 0);
    /* VT_BSTR (8) 以上の型は、受けた側が解放する値を持ちうる。 */
    if (result >= 0 && (value[0] & 0xFFFFu) >= 8u && (value[0] & 0xFFFFu) != 11u) {
        CrtUnsupported("Shell.Explorer", "解放の要る値で答えた周りの性質");
    }
}

/* サイトの入れ物 (IOleContainer) を尋ねる。 */
static void container(const Browser *browser) {
    COM got = NULL;
    ((CALL1)SLOT(browser->client, 5))(browser->client, word(&got));
    drop(&got);
}

/* サイトのウィンドウ (IOleWindow::GetWindow)。 */
static HWND site_window(const Browser *browser) {
    HWND hwnd = NULL;
    HRESULT result = ((CALL1)SLOT(browser->site, 3))(browser->site, word(&hwnd));
    if (result != S_OK || hwnd == NULL) {
        CrtUnsupported("Shell.Explorer", "ウィンドウを答えないサイト");
    }
    return hwnd;
}

static void status(const Browser *browser, const WCHAR *text) {
    ((CALL1)SLOT(browser->frame, 12))(browser->frame, word(text));
}

static void modeless(const Browser *browser, BOOL enable) {
    ((CALL1)SLOT(browser->frame, 13))(browser->frame, (DWORD)enable);
}

/* 活性の部品の名前 (webhost の標準エラー)。 */
static const WCHAR ITEM[] = u"item";
/* 日本語の機械の状態の文 (webhost の標準エラー)。 */
static const WCHAR EMPTY[] = u"";
static const WCHAR STARTING[] = u"\x30B5\x30A4\x30C8 about:blank \x304B\x3089\x306E\x30C0\x30A6\x30F3\x30ED\x30FC\x30C9\x3092\x958B\x59CB\x3057\x307E\x3059";
static const WCHAR LOADING[] = u"\x30B5\x30A4\x30C8 about:blank \x304B\x3089\x30C0\x30A6\x30F3\x30ED\x30FC\x30C9\x3057\x3066\x3044\x307E\x3059";
static const WCHAR DONE[] = u"\x5B8C\x4E86";

/* ウィンドウ。 */

static BOOL registered;

static HWND child(LPCSTR name, DWORD style, int cx, int cy, HWND parent) {
    HWND hwnd = CreateWindowExA(0, name, NULL, style, 0, 0, cx, cy, parent, NULL, NULL, NULL);
    if (hwnd == NULL) {
        CrtUnsupported("Shell.Explorer", "部品のウィンドウを作れない");
    }
    return hwnd;
}

/*
 * 文書を替えた後、メッセージを取り出した所で出す知らせと、文書のウィンドウ (webhost.golden の pump hidden と tree pumped)。
 */
static void loaded(Browser *browser) {
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, EMPTY);
    probe(browser, &IID_SERVICE_PROVIDER);
    modeless(browser, FALSE);
    modeless(browser, TRUE);
    modeless(browser, FALSE);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, EMPTY);
    modeless(browser, TRUE);
    modeless(browser, FALSE);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, EMPTY);
    probe(browser, &IID_SERVICE_PROVIDER);
    modeless(browser, TRUE);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, DONE);
    probe(browser, &IID_SERVICE_PROVIDER);
    if (browser->server == NULL) {
        browser->server = child("Internet Explorer_Server", SERVER_STYLE, browser->cx, browser->cy, browser->holder);
        SetWindowLongA(browser->server, GWL_USERDATA, (LONG)browser);
    }
    /* 見えていれば、描く前と、文書のウィンドウを初めて描いた後にも知らせる (webaway.golden の pump)。 */
    if (IsWindowVisible(browser->view)) {
        modeless(browser, FALSE);
        modeless(browser, TRUE);
        browser->painting = TRUE;
    }
}

/* 部品の三つのウィンドウの手続き。部品 (Browser) は GWL_USERDATA にある。 */
static HRESULT WINAPI view_proc(HWND hwnd, UINT msg, DWORD wparam, DWORD lparam) {
    Browser *browser = (Browser *)GetWindowLongA(hwnd, GWL_USERDATA);
    if (browser != NULL) {
        if (msg == WM_LOADED && hwnd == browser->holder) {
            loaded(browser);
            return 0;
        }
        /* 部品の中へ、または外へフォーカスが移ると、サイトの IOleControlSite に知らせる。 */
        if ((msg == WM_SETFOCUS || msg == WM_KILLFOCUS) && hwnd == browser->view) {
            probe(browser, &IID_CONTROL_SITE);
        }
        if (msg == WM_PAINT && hwnd == browser->server && browser->painting) {
            browser->painting = FALSE;
            DefWindowProcA(hwnd, msg, wparam, lparam);
            probe(browser, &IID_SERVICE_PROVIDER);
            return 0;
        }
        if (msg == WM_DESTROY) {
            if (hwnd == browser->view) {
                PageClose(hwnd);
                browser->view = NULL;
                browser->in_place = FALSE;
                browser->ui_active = FALSE;
            } else if (hwnd == browser->server) {
                browser->server = NULL;
            } else if (hwnd == browser->holder) {
                browser->holder = NULL;
                /* 閉じる間は、枠を放した後に消えるので知らせない (webclose.golden)。 */
                if (!browser->closed) {
                    modeless(browser, FALSE);
                    probe(browser, &IID_SERVICE_PROVIDER);
                    status(browser, DONE);
                    modeless(browser, TRUE);
                }
            }
            SetWindowLongA(hwnd, GWL_USERDATA, 0);
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void register_class(LPCSTR name) {
    WNDCLASSA wc = {0, view_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, NULL};
    wc.class_name = name;
    if (RegisterClassA(&wc) == 0) {
        CrtUnsupported("Shell.Explorer", "部品のウィンドウを作れない");
    }
}

/* 参照と口。 */

static HRESULT browser_query(Browser *browser, const GUID *iid, void **got);
static LONG browser_release(Browser *browser);
static HRESULT document_query(Document *document, const GUID *iid, void **got);
static LONG document_release(Document *document);

#define BROWSER(face) ((Browser *)(face)->owner)
#define DOCUMENT(face) ((Document *)(face)->owner)

static HRESULT WINAPI browser_face_query(Face *self, const GUID *iid, void **got) {
    return browser_query(BROWSER(self), iid, got);
}
static LONG WINAPI browser_face_addref(Face *self) {
    return ++BROWSER(self)->refs;
}
static LONG WINAPI browser_face_release(Face *self) {
    return browser_release(BROWSER(self));
}
static HRESULT WINAPI document_face_query(Face *self, const GUID *iid, void **got) {
    return document_query(DOCUMENT(self), iid, got);
}
static LONG WINAPI document_face_addref(Face *self) {
    return ++DOCUMENT(self)->refs;
}
static LONG WINAPI document_face_release(Face *self) {
    return document_release(DOCUMENT(self));
}

/* IOleObject。 */

static HRESULT WINAPI ole_set_client_site(Face *self, COM client) {
    Browser *browser = BROWSER(self);
    HWND parent;
    if (browser->closed && client == NULL) {
        drop(&browser->dispatch);
        drop(&browser->client);
        return S_OK;
    }
    if (browser->closed || browser->client != NULL || client == NULL) {
        CrtUnsupported("Shell.Explorer", "サイトの付け替えか取り外し");
    }
    retain(client);
    browser->client = client;
    probe(browser, &IID_SERVICE_PROVIDER);
    container(browser);
    browser->site = ask(client, &IID_IN_PLACE_SITE);
    if (browser->site == NULL) {
        CrtUnsupported("Shell.Explorer", "ウィンドウを答えないサイト");
    }
    parent = site_window(browser);
    drop(&browser->site);
    probe(browser, &IID_SERVICE_PROVIDER);
    if (!registered) {
        registered = TRUE;
        register_class("Shell Embedding");
        register_class("Shell DocObject View");
        register_class("Internet Explorer_Server");
    }
    browser->view = child("Shell Embedding", VIEW_STYLE, 0, 0, parent);
    SetWindowLongA(browser->view, GWL_USERDATA, (LONG)browser);
    PageOpen(browser->view);
    browser->dispatch = ask(client, &IID_DISPATCH);
    ambient(browser, AMBIENT_OFFLINE);
    ambient(browser, AMBIENT_SILENT);
    return S_OK;
}

/*
 * 動いている部品を閉じる。フォーカスが部品にあれば埋め込む側のウィンドウへ返し、他にあれば動かさず (webaway.golden の close)、部品の
 * ウィンドウを壊す (webclose.golden の close)。
 */
static HRESULT WINAPI ole_close(Face *self, DWORD save) {
    Browser *browser = BROWSER(self);
    BOOL shown = browser->server != NULL;
    HWND focus = GetFocus();
    if (save != OLECLOSE_NOSAVE || browser->document == NULL || browser->view == NULL ||
        (focus != NULL && (focus == browser->holder || focus == browser->server))) {
        CrtUnsupported("Shell.Explorer", "測っていない時点の部品の終わり");
    }
    browser->closed = TRUE;
    ((CALL2)SLOT(browser->frame, 8))(browser->frame, 0, 0);
    ((CALL1)SLOT(browser->site, 10))(browser->site, FALSE);
    probe(browser, &IID_CONTROL_SITE);
    if (focus == browser->view) {
        SetFocus(GetParent(browser->view));
    }
    ((CALL0)SLOT(browser->site, 11))(browser->site);
    if (shown) {
        probe(browser, &IID_SERVICE_PROVIDER);
    }
    drop(&browser->frame);
    drop(&browser->site);
    DestroyWindow(browser->view);
    return S_OK;
}

/* 部品をサイトの中で動かし始める (webhost.golden の verb.inplace)。 */
static void activate(Browser *browser) {
    /* OLEINPLACEFRAMEINFO (cb・fMDIApp・hwndFrame・haccel・cAccelEntries)。 */
    DWORD info[5] = {20, 0, 0, 0, 0};
    RECT position = {0, 0, 0, 0};
    RECT clip = {0, 0, 0, 0};
    COM document = NULL;
    browser->site = ask(browser->client, &IID_IN_PLACE_SITE);
    if (browser->site == NULL || ((CALL0)SLOT(browser->site, 5))(browser->site) != S_OK) {
        CrtUnsupported("Shell.Explorer", "その場で動かすことを拒むサイト");
    }
    site_window(browser);
    ((CALL0)SLOT(browser->site, 6))(browser->site);
    if (((CALL5)SLOT(browser->site, 8))(browser->site, word(&browser->frame), word(&document), word(&position), word(&clip), word(info)) != S_OK || browser->frame == NULL) {
        CrtUnsupported("Shell.Explorer", "その場で動かすことを拒むサイト");
    }
    drop(&document);
    browser->cx = position.right - position.left;
    browser->cy = position.bottom - position.top;
    MoveWindow(browser->view, position.left, position.top, browser->cx, browser->cy, TRUE);
    browser->in_place = TRUE;
    ((CALL0)SLOT(browser->client, 6))(browser->client);
    probe(browser, &IID_SERVICE_PROVIDER);
    probe(browser, &IID_COMMAND_TARGET);
    container(browser);
    site_window(browser);
}

static HRESULT WINAPI ole_do_verb(Face *self, LONG verb, void *msg, COM active_site, LONG index, HWND parent, const RECT *rect) {
    Browser *browser = BROWSER(self);
    (void)active_site;
    (void)parent;
    (void)rect;
    if (browser->client == NULL || msg != NULL || index != 0) {
        CrtUnsupported("Shell.Explorer", "測っていない動詞か、サイトの無い動詞");
    }
    if (verb != OLEIVERB_INPLACEACTIVATE && !browser->in_place) {
        CrtUnsupported("Shell.Explorer", "測っていない動詞か、サイトの無い動詞");
    }
    if (verb == OLEIVERB_INPLACEACTIVATE && !browser->in_place) {
        activate(browser);
    } else if (verb == OLEIVERB_UIACTIVATE && !browser->ui_active) {
        ((CALL0)SLOT(browser->site, 7))(browser->site);
        ((CALL2)SLOT(browser->frame, 8))(browser->frame, word(&browser->active), word(ITEM));
        ((CALL3)SLOT(browser->frame, 10))(browser->frame, 0, 0, 0);
        SetFocus(browser->view);
        browser->ui_active = TRUE;
    } else if (verb != OLEIVERB_SHOW) {
        CrtUnsupported("Shell.Explorer", "測っていない動詞か、サイトの無い動詞");
    }
    return S_OK;
}

/* IPersistStreamInit (部品)。 */

static HRESULT WINAPI persist_init_new(Face *self) {
    Browser *browser = BROWSER(self);
    if (browser->client != NULL) {
        probe(browser, &IID_SERVICE_PROVIDER);
    }
    return S_OK;
}

/* IWebBrowser2。 */

static HRESULT WINAPI web_put_offline(Face *self, DWORD offline) {
    BROWSER(self)->offline = (WORD)offline;
    return S_OK;
}

static HRESULT WINAPI web_get_document(Face *self, void **got) {
    Browser *browser = BROWSER(self);
    if (got == NULL) {
        return E_POINTER;
    }
    if (browser->document == NULL) {
        *got = NULL;
        return S_FALSE;
    }
    browser->document->refs++;
    *got = &browser->document->unknown;
    return S_OK;
}

/* `url` が about:blank か。 */
static BOOL blank(const WCHAR *url) {
    static const char NAME[] = "about:blank";
    int at;
    if (url == NULL) {
        return FALSE;
    }
    for (at = 0; NAME[at] != 0; at++) {
        if (url[at] != (WCHAR)NAME[at]) {
            return FALSE;
        }
    }
    return url[at] == 0;
}

/* VARIANT へのポインタ `value` が、渡さなかったのと同じ (NULL・VT_EMPTY・VT_NULL) か。 */
static BOOL absent(const DWORD *value) {
    return value == NULL || (value[0] & 0xFFFFu) <= 1u;
}

static Document *document_new(Browser *browser);

static HRESULT WINAPI web_navigate(Face *self, const WCHAR *url, const DWORD *flags, const DWORD *target, const DWORD *post, const DWORD *headers) {
    Browser *browser = BROWSER(self);
    if (!blank(url) || !absent(flags) || !absent(target) || !absent(post) || !absent(headers)) {
        CrtUnsupported("IWebBrowser2::Navigate", "about:blank の他のページ");
    }
    if (!browser->ui_active || browser->document != NULL) {
        CrtUnsupported("IWebBrowser2::Navigate", "動き始めていない部品か、二度目のページ");
    }
    ambient(browser, AMBIENT_USERMODE);
    probe(browser, &IID_SERVICE_PROVIDER);
    modeless(browser, FALSE);
    probe(browser, &IID_SERVICE_PROVIDER);
    probe(browser, &IID_DOC_HOST_UI);
    probe(browser, &IID_DOC_HOST_UI2);
    probe(browser, &IID_DOC_HOST_SHOW_UI);
    probe(browser, &IID_PROPERTY_NOTIFY);
    probe(browser, &IID_COMMAND_TARGET);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, STARTING);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, LOADING);
    probe(browser, &IID_SERVICE_PROVIDER);
    ambient(browser, AMBIENT_USERMODE);
    probe(browser, &IID_SERVICE_PROVIDER);
    ambient(browser, AMBIENT_USERMODE);
    ambient(browser, AMBIENT_DOWNLOAD);
    ambient(browser, AMBIENT_AGENT);
    probe(browser, &IID_DOCUMENT_SITE);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, EMPTY);
    probe(browser, &IID_SERVICE_PROVIDER);
    status(browser, EMPTY);
    probe(browser, &IID_SERVICE_PROVIDER);
    modeless(browser, TRUE);
    probe(browser, &IID_SERVICE_PROVIDER);
    browser->holder = child("Shell DocObject View", VIEW_STYLE, browser->cx, browser->cy, browser->view);
    SetWindowLongA(browser->holder, GWL_USERDATA, (LONG)browser);
    browser->document = document_new(browser);
    if (browser->document == NULL) {
        return E_OUTOFMEMORY;
    }
    browser->refs += KEPT_REFERENCES;
    return S_OK;
}

/* IOleInPlaceObject。 */

/* 閉じた部品には止めるものが無い (webclose.golden の ui.deactivate と inplace.deactivate)。 */
static HRESULT deactivated(const Browser *browser, HRESULT answer) {
    if (!browser->closed) {
        CrtUnsupported("Shell.Explorer", "測っていない時点の部品の終わり");
    }
    return answer;
}

static HRESULT WINAPI place_deactivate(Face *self) {
    return deactivated(BROWSER(self), S_OK);
}

static HRESULT WINAPI place_ui_deactivate(Face *self) {
    return deactivated(BROWSER(self), E_INVALIDARG);
}

static HRESULT WINAPI place_set_rects(Face *self, const RECT *position, const RECT *clip) {
    Browser *browser = BROWSER(self);
    if (position == NULL || clip == NULL) {
        return E_POINTER;
    }
    if (!browser->in_place) {
        CrtUnsupported("Shell.Explorer", "動き始めていない部品の長方形");
    }
    browser->cx = position->right - position->left;
    browser->cy = position->bottom - position->top;
    MoveWindow(browser->view, position->left, position->top, browser->cx, browser->cy, TRUE);
    if (browser->holder != NULL) {
        MoveWindow(browser->holder, 0, 0, browser->cx, browser->cy, TRUE);
    }
    if (browser->server != NULL) {
        MoveWindow(browser->server, 0, 0, browser->cx, browser->cy, TRUE);
    }
    return S_OK;
}

/* IPersistStreamInit (文書)。 */

static HRESULT WINAPI document_init_new(Face *self) {
    Browser *browser = DOCUMENT(self)->browser;
    if (browser == NULL || browser->view == NULL) {
        CrtUnsupported("Shell.Explorer", "消えた部品の文書");
    }
    probe(browser, &IID_SERVICE_PROVIDER);
    return S_OK;
}

static HRESULT WINAPI document_load(Face *self, void *stream) {
    Browser *browser = DOCUMENT(self)->browser;
    if (browser == NULL || browser->view == NULL) {
        CrtUnsupported("Shell.Explorer", "消えた部品の文書");
    }
    probe(browser, &IID_SERVICE_PROVIDER);
    if (!PageLoad(browser->view, stream)) {
        CrtUnsupported("Shell.Explorer", "HGLOBAL の上の流れでない文書");
    }
    PostMessageA(browser->holder, WM_LOADED, 0, 0);
    return S_OK;
}

/* 仮想関数の表 (oleidl.h・ocidl.h・exdisp.h の宣言の順)。 */

#define UNKNOWN(kind) (void *)kind##_face_query, (void *)kind##_face_addref, (void *)kind##_face_release
#define NONE (void *)missing
#define NONE4 NONE, NONE, NONE, NONE
#define NONE10 NONE4, NONE4, NONE, NONE

/* 0..23: SetClientSite は 3、Close は 6、DoVerb は 11。 */
static void *const OLE_TABLE[24] = {UNKNOWN(browser), (void *)ole_set_client_site, NONE, NONE, (void *)ole_close, NONE4, (void *)ole_do_verb, NONE10, NONE, NONE};
/* 0..8: InitNew は 8、Load は 5。 */
static void *const PERSIST_TABLE[9] = {UNKNOWN(browser), NONE4, NONE, (void *)persist_init_new};
static void *const DOCUMENT_PERSIST_TABLE[9] = {UNKNOWN(document), NONE, NONE, (void *)document_load, NONE, NONE, (void *)document_init_new};
/* 0..69: Navigate は 11、get_Document は 18、put_Offline は 58。 */
static void *const WEB_TABLE[70] = {UNKNOWN(browser), NONE4, NONE4, (void *)web_navigate, NONE4, NONE, NONE, (void *)web_get_document,
                                    NONE10, NONE10, NONE10, NONE4, NONE4, NONE, (void *)web_put_offline, NONE10, NONE};
/* 0..8: InPlaceDeactivate は 5、UIDeactivate は 6、SetObjectRects は 7。 */
static void *const PLACE_TABLE[9] = {UNKNOWN(browser), NONE, NONE, (void *)place_deactivate, (void *)place_ui_deactivate, (void *)place_set_rects, NONE};
/* IOleInPlaceActiveObject (0..9)。 */
static void *const ACTIVE_TABLE[10] = {UNKNOWN(browser), NONE4, NONE, NONE, NONE};
/* IHTMLDocument2 (0..115)。 */
static void *const DOCUMENT_TABLE[116] = {UNKNOWN(document), NONE10, NONE10, NONE10, NONE10, NONE10, NONE10, NONE10, NONE10, NONE10, NONE10, NONE10,
                                          NONE, NONE, NONE};

static HRESULT browser_query(Browser *browser, const GUID *iid, void **got) {
    if (got == NULL) {
        return E_POINTER;
    }
    if (same(iid, &IID_UNKNOWN) || same(iid, &IID_OLE_OBJECT)) {
        *got = &browser->ole;
    } else if (same(iid, &IID_PERSIST_STREAM_INIT)) {
        *got = &browser->persist;
    } else if (same(iid, &IID_WEB_BROWSER2)) {
        *got = &browser->web;
    } else if (same(iid, &IID_IN_PLACE_OBJECT)) {
        *got = &browser->place;
    } else {
        CrtUnsupported("Shell.Explorer", "測っていないインターフェイスの問い合わせ");
    }
    browser->refs++;
    return S_OK;
}

static HRESULT document_query(Document *document, const GUID *iid, void **got) {
    if (got == NULL) {
        return E_POINTER;
    }
    if (same(iid, &IID_UNKNOWN)) {
        *got = &document->unknown;
    } else if (same(iid, &IID_PERSIST_STREAM_INIT)) {
        *got = &document->persist;
    } else {
        CrtUnsupported("Shell.Explorer", "測っていないインターフェイスの問い合わせ");
    }
    document->refs++;
    return S_OK;
}

static LONG browser_release(Browser *browser) {
    if (--browser->refs != 0) {
        return browser->refs;
    }
    if (browser->view != NULL) {
        DestroyWindow(browser->view);
    }
    if (browser->document != NULL) {
        browser->document->browser = NULL;
        document_release(browser->document);
    }
    drop(&browser->dispatch);
    drop(&browser->frame);
    drop(&browser->site);
    drop(&browser->client);
    HeapFree(GetProcessHeap(), 0, browser);
    return 0;
}

static LONG document_release(Document *document) {
    if (--document->refs != 0) {
        return document->refs;
    }
    HeapFree(GetProcessHeap(), 0, document);
    return 0;
}

static void face(Face *made, VTABLE table, void *owner) {
    made->table = table;
    made->owner = owner;
}

/* 部品が一つの参照を持つ、新しい文書。 */
static Document *document_new(Browser *browser) {
    Document *document = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof *document);
    if (document != NULL) {
        document->refs = 1;
        document->browser = browser;
        face(&document->unknown, DOCUMENT_TABLE, document);
        face(&document->persist, DOCUMENT_PERSIST_TABLE, document);
    }
    return document;
}

/* 新しい部品の口 `iid` を `*got` に置く (CoCreateInstance の Shell.Explorer が呼ぶ)。 */
HRESULT WINAPI CreateWebBrowser(const GUID *iid, void **got) {
    HRESULT result;
    Browser *browser = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof *browser);
    if (browser == NULL) {
        *got = NULL;
        return E_OUTOFMEMORY;
    }
    browser->refs = 1;
    face(&browser->ole, OLE_TABLE, browser);
    face(&browser->persist, PERSIST_TABLE, browser);
    face(&browser->web, WEB_TABLE, browser);
    face(&browser->place, PLACE_TABLE, browser);
    face(&browser->active, ACTIVE_TABLE, browser);
    result = browser_query(browser, iid, got);
    browser_release(browser);
    return result;
}
