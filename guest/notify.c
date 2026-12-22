/*
 * SendNotifyMessageA (user32)。体験版 c02c の Inno Setup の子 trial.tmp は、親のプロセスの隠れた窓 (InnoSetupLdrWindow) に
 * SendNotifyMessageA(窓, WM_USER + 150, 10001, 0) を送る。
 *
 * 同じスレッドの窓へ送ると、手続きをその場で呼ぶか。別のスレッドから送ると、待たずに答えるか、手続きは受け取る側のスレッドで
 * いつ (PeekMessageA の中で、投函したメッセージより前か) 呼ばれるか、手続きの中の InSendMessage・InSendMessageEx の値、
 * 送った側の答えと最後のエラー (呼ぶ前に 1234) を書く。手続きは 0x496 と WM_USER + 1 の他は書かない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI SendNotifyMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI InSendMessage(void);
IMPORT DWORD WINAPI InSendMessageEx(LPVOID reserved);

#define MARK 1234u
#define NOTIFY 0x0496u
#define POSTED 0x0401u

static HWND window;
static HANDLE sent;
static BOOL worker_got;
static DWORD worker_error;
static BOOL worker_posted;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error;
    if (msg != NOTIFY && msg != POSTED) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    error = GetLastError();
    put("proc msg=");
    put_hex(msg);
    put(" wparam=");
    put_hex(wparam);
    put(" lparam=");
    put_hex((DWORD)lparam);
    put(" in_send=");
    put_hex((DWORD)InSendMessage());
    put(" in_send_ex=");
    put_hex(InSendMessageEx(NULL));
    put(" error=");
    put_hex(error);
    put("\r\n");
    return 77;
}

static DWORD WINAPI worker(LPVOID unused) {
    (void)unused;
    SetLastError(MARK);
    worker_got = SendNotifyMessageA(window, NOTIFY, 0x2711, 0);
    worker_error = GetLastError();
    worker_posted = PostMessageA(window, POSTED, 3, 4);
    SetEvent(sent);
    return 0;
}

static void drain(void) {
    MSG msg;
    int i;
    for (i = 0; i < 20; i++) {
        BOOL got;
        put("peek.call\r\n");
        got = PeekMessageA(&msg, NULL, 0, 0, 1);
        if (!got) {
            put("peek=0\r\n");
            return;
        }
        if (msg.message >= 0xC000u) {
            continue;
        }
        put("peek msg=");
        put_hex(msg.message);
        put("\r\n");
        DispatchMessageA(&msg);
    }
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    BOOL got;
    HANDLE thread;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("notify: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeNotify";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeNotify", "SakeNotify", 0x80000000u, 0, 0, 0, 0, NULL, NULL, module, NULL);
    line("window", window != NULL);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
    }
    put("same.call\r\n");
    SetLastError(MARK);
    got = SendNotifyMessageA(window, NOTIFY, 1, 2);
    put("same returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    sent = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    line("wait", WaitForSingleObject(sent, 5000));
    put("other returned=");
    put_hex((DWORD)worker_got);
    put(" error=");
    put_hex(worker_error);
    put(" posted=");
    put_hex((DWORD)worker_posted);
    put("\r\n");
    line("thread.wait", WaitForSingleObject(thread, 5000));
    drain();
    DestroyWindow(window);
    put("notify: end\r\n");
    ExitProcess(42);
}
