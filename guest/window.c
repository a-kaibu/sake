/*
 * ウィンドウとメッセージの縦断シナリオ (C1): ウィンドウクラス、隠れたポップアップの作成と破棄、
 * 再入する SendMessage、PostMessage の順序と範囲の指定、タイマ (WM_TIMER の優先度、まとめ、
 * TIMERPROC)、PostQuitMessage。
 *
 * ウィンドウの手続きは受け取った全てのメッセージを書く (知らない番号も)。同じ実行ファイルを
 * Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値
 * (ハンドル、アトム、時刻) を含めない。
 */
#include "out.h"
#include "input.h"

#define WM_NEST (WM_APP + 0)
#define WM_INNER (WM_APP + 1)
#define WM_POSTED_INSIDE (WM_APP + 2)
#define WM_POSTED (WM_APP + 3)
#define WM_FIRST (WM_APP + 5)
#define WM_SECOND (WM_APP + 6)
#define WM_BEFORE_TIMER (WM_APP + 7)

static int depth;
static DWORD timer_proc_calls;
static UINT_PTR thread_timer;

static void message(const char *where, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(where);
    put(" depth=");
    put_hex((DWORD)depth);
    put(" msg=");
    put_hex(msg);
    switch (msg) {
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put(" name=");
        put(cs->name);
        put(" style=");
        put_hex((DWORD)cs->style);
        put(" x=");
        put_hex((DWORD)cs->x);
        put(" y=");
        put_hex((DWORD)cs->y);
        put(" cx=");
        put_hex((DWORD)cs->cx);
        put(" cy=");
        put_hex((DWORD)cs->cy);
        put(" param=");
        put_hex((DWORD)cs->create_params);
        break;
    }
    case WM_NCCALCSIZE: {
        const RECT *rect = (const RECT *)lparam;
        put(" wparam=");
        put_hex(wparam);
        put(" rect=");
        put_hex((DWORD)rect->left);
        put(",");
        put_hex((DWORD)rect->top);
        put(",");
        put_hex((DWORD)rect->right);
        put(",");
        put_hex((DWORD)rect->bottom);
        break;
    }
    case WM_SIZE:
    case WM_MOVE:
    case WM_TIMER:
    case WM_NEST:
    case WM_INNER:
    case WM_POSTED_INSIDE:
    case WM_POSTED:
    case WM_FIRST:
    case WM_SECOND:
    case WM_BEFORE_TIMER:
        put(" wparam=");
        put_hex(wparam);
        put(" lparam=");
        put_hex((DWORD)lparam);
        break;
    default:
        break;
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    message("proc", msg, wparam, lparam);
    switch (msg) {
    case WM_NEST:
        depth++;
        result = SendMessageA(hwnd, WM_INNER, 5, 6);
        line("proc.inner.result", (DWORD)result);
        line("proc.post.inside", (DWORD)PostMessageA(hwnd, WM_POSTED_INSIDE, 9, 10));
        depth--;
        return 0x100 + (LRESULT)(wparam + lparam);
    case WM_INNER:
        return (LRESULT)(wparam * lparam);
    case WM_DESTROY:
        PostQuitMessage(3);
        return 0;
    default:
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
}

static void CALLBACK on_timer(HWND hwnd, UINT msg, UINT_PTR id, DWORD time) {
    (void)time;
    timer_proc_calls++;
    line("timerproc.hwnd", (DWORD)hwnd);
    line("timerproc.msg", msg);
    line("timerproc.id", id == thread_timer);
}

/* イベントを作らずに待つ: 誰も知らせないイベントを期限つきで待つ。 */
static void pause(HANDLE event, DWORD millis) {
    line("pause", WaitForSingleObject(event, millis));
}

static void show(const char *name, const MSG *msg, HWND window) {
    put(name);
    put(" own=");
    put_hex(msg->hwnd == window);
    put(" msg=");
    put_hex(msg->message);
    put(" wparam=");
    put_hex(msg->wparam);
    put(" lparam=");
    put_hex((DWORD)msg->lparam);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance;
    HWND window;
    HANDLE event;
    MSG msg;
    ATOM atom;
    BOOL got;
    int timers;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("window: start\r\n");
    instance = GetModuleHandleA(NULL);
    line("instance.ok", instance != NULL);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);

    /* クラス: 同じ名前は二度登録できない。 */
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWindow";
    atom = RegisterClassA(&wc);
    line("class.atom", atom >= 0xC000u);
    SetLastError(0);
    line("class.again", RegisterClassA(&wc));
    line("class.again.error", GetLastError());

    /* 作成: 隠れたポップアップ。作成中のメッセージは CreateWindowExA の中で届く。 */
    put("create: begin\r\n");
    window = CreateWindowExA(0, "sakewindow", "first", WS_POPUP, 10, 20, 200, 100, NULL, NULL, instance, (LPVOID)0x1234);
    put("create: end\r\n");
    line("create.ok", window != NULL);
    line("userdata", (DWORD)GetWindowLongA(window, GWL_USERDATA));
    line("userdata.old", (DWORD)SetWindowLongA(window, GWL_USERDATA, 0x5678));
    line("userdata.new", (DWORD)GetWindowLongA(window, GWL_USERDATA));

    /* 再入: 手続きの中の SendMessageA は手続きを入れ子で呼ぶ。中で出した PostMessageA は後で届く。 */
    line("send.result", (DWORD)SendMessageA(window, WM_NEST, 1, 2));
    line("post", (DWORD)PostMessageA(window, WM_POSTED, 7, 8));
    got = PeekMessageA(&msg, NULL, 0, 0, PM_NOREMOVE);
    line("peek.keep", (DWORD)got);
    show("peek.keep", &msg, window);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        show("peek", &msg, window);
        line("dispatch", (DWORD)DispatchMessageA(&msg));
    }
    line("peek.empty", (DWORD)PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE));

    /* 投函された同じキーは一つにまとめず、押し・離しの引数と順序を保つ。 */
    line("post.down", (DWORD)PostMessageA(window, WM_KEYDOWN, 'A', 0x001E0001));
    line("post.down", (DWORD)PostMessageA(window, WM_KEYDOWN, 'A', 0x001E0001));
    line("post.up", (DWORD)PostMessageA(window, WM_KEYUP, 'A', (LPARAM)0xC01E0001));
    while (PeekMessageA(&msg, window, WM_KEYDOWN, WM_KEYUP, PM_REMOVE))
        show("post.key", &msg, window);

    /* 範囲の指定: 範囲の中のメッセージが先に取り出される。 */
    PostMessageA(window, WM_FIRST, 1, 0);
    PostMessageA(window, WM_SECOND, 2, 0);
    line("get.range", (DWORD)GetMessageA(&msg, NULL, WM_SECOND, WM_SECOND));
    show("get.range", &msg, window);
    line("get.rest", (DWORD)GetMessageA(&msg, window, 0, 0));
    show("get.rest", &msg, window);

    /* タイマ: 期限を過ぎた WM_TIMER は投函したメッセージの後に、何周期過ぎても一つだけ届く。 */
    line("timer.set", (DWORD)SetTimer(window, 7, 10, NULL));
    pause(event, 50);
    PostMessageA(window, WM_BEFORE_TIMER, 0, 0);
    for (timers = 0; timers < 2; timers++) {
        line("get.timer", (DWORD)GetMessageA(&msg, NULL, 0, 0));
        show("get.timer", &msg, window);
        line("dispatch", (DWORD)DispatchMessageA(&msg));
    }
    line("timer.kill", (DWORD)KillTimer(window, 7));
    SetLastError(0);
    line("timer.kill.again", (DWORD)KillTimer(window, 7));
    line("timer.kill.again.error", GetLastError());
    line("timer.none", (DWORD)PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE));

    /* 待つ GetMessageA: 次の WM_TIMER まで待つ。周期ごとに届く。 */
    line("timer.set", (DWORD)SetTimer(window, 8, 10, NULL));
    for (timers = 0; timers < 3; timers++) {
        line("get.wait", (DWORD)GetMessageA(&msg, NULL, 0, 0));
        show("get.wait", &msg, window);
    }
    KillTimer(window, 8);

    /* TIMERPROC: ウィンドウの無いタイマは DispatchMessageA が手続きを呼ぶ。 */
    thread_timer = SetTimer(NULL, 0, 10, on_timer);
    line("timer.thread", thread_timer != 0);
    line("get.thread", (DWORD)GetMessageA(&msg, NULL, 0, 0));
    line("get.thread.hwnd", (DWORD)msg.hwnd);
    line("get.thread.msg", msg.message);
    line("get.thread.id", msg.wparam == thread_timer);
    line("get.thread.proc", msg.lparam == (LPARAM)on_timer);
    line("dispatch", (DWORD)DispatchMessageA(&msg));
    line("timerproc.calls", timer_proc_calls);
    line("timer.thread.kill", (DWORD)KillTimer(NULL, thread_timer));

    /* 破棄: WM_DESTROY の中の PostQuitMessage で GetMessageA が 0 を返す。 */
    put("destroy: begin\r\n");
    line("destroy", (DWORD)DestroyWindow(window));
    put("destroy: end\r\n");
    line("iswindow", (DWORD)IsWindow(window));
    SetLastError(0);
    line("send.destroyed", (DWORD)SendMessageA(window, WM_NEST, 0, 0));
    line("send.destroyed.error", GetLastError());
    SetLastError(0);
    line("post.destroyed", (DWORD)PostMessageA(window, WM_POSTED, 0, 0));
    line("post.destroyed.error", GetLastError());
    line("get.quit", (DWORD)GetMessageA(&msg, NULL, 0, 0));
    line("get.quit.msg", msg.message);
    line("get.quit.wparam", msg.wparam);
    line("unregister", (DWORD)UnregisterClassA("SAKEWINDOW", instance));

    put("window: done\r\n");
    ExitProcess(42);
}
