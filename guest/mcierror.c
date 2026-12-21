/*
 * MCI のエラーの文を返す mciGetErrorStringA の縦断シナリオ (体験版 2199 は、開いていない別名への mciSendStringA の
 * 答え 0x107 を 256 バイトの入れ物で文にする)。
 *
 * 0 から 65535 の番号のうち答えが 0 でないものと、答えが 0 で最後のエラーが前の番号と変わる番号と、代表の番号 (0・255・353・文の
 * 束の穴 0x15・束の無い 0x3000・上の 16 ビットに装置の番号の付いた 0x107 など) の、
 * 答え・最後のエラー・文の長さ・0 の後のバイトが変わらないか・文 (改行は |) を書く。短い入れ物 (1・2・10・11・全体・全体 + 1)、0 の大きさ、
 * NULL の入れ物も書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI mciGetErrorStringA(DWORD error, char *text, UINT size);

#define MARK 1234u

static char text[600];

static BOOL ask(DWORD error, UINT size, DWORD *last) {
    UINT i;
    BOOL result;
    for (i = 0; i < sizeof text; i++) {
        text[i] = 'Z';
    }
    SetLastError(MARK);
    result = mciGetErrorStringA(error, text, size);
    *last = GetLastError();
    return result;
}

static UINT show(const char *name, DWORD error, UINT size, int always) {
    DWORD last;
    UINT n = 0;
    UINT i;
    BOOL result = ask(error, size, &last);
    if (!always && result == 0) {
        return 0;
    }
    while (n < sizeof text && text[n] != 0 && text[n] != 'Z') {
        n++;
    }
    put(name);
    put("=");
    put_hex(error);
    put(" size=");
    put_hex(size);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(last);
    put(" length=");
    put_hex(n);
    put(" ended=");
    put_hex(n < sizeof text && text[n] == 0);
    put(" after=");
    put_hex(n + 1 < sizeof text ? (DWORD)(unsigned char)text[n + 1] : 0);
    put(" text=");
    text[n < sizeof text ? n : sizeof text - 1] = 0;
    for (i = 0; i < n; i++) {
        if (text[i] == '\n') {
            text[i] = '|';
        }
    }
    put(text);
    put("\r\n");
    return n;
}

void entry(void) {
    DWORD error;
    DWORD last = MARK;
    UINT whole;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mcierror: start\r\n");
    for (error = 0; error < 0x10000; error++) {
        BOOL result;
        SetLastError(MARK);
        result = mciGetErrorStringA(error, text, sizeof text);
        if (result) {
            show("code", error, 512, 0);
        } else if (GetLastError() != last || error == 0) {
            last = GetLastError();
            line("missing", error);
            line("missing.error", last);
        }
    }
    show("none", 0, 256, 1);
    show("none", 255, 256, 1);
    show("none", 353, 256, 1);
    show("none", 0x80000107u, 256, 1);
    show("device", 0x00010107u, 256, 1);
    whole = show("game", 0x107u, 256, 1);
    show("whole", 0x107u, whole, 1);
    show("whole.more", 0x107u, whole + 1, 1);
    show("short", 0x107u, 1, 1);
    show("short", 0x107u, 2, 1);
    show("short", 0x107u, 10, 1);
    show("short", 0x107u, 11, 1);
    show("zero", 0x107u, 0, 1);
    show("hole", 0x15u, 256, 1);
    show("hole", 0x15u, 0, 1);
    show("hole", 0x15u, 1, 1);
    show("absent", 0x3000u, 0, 1);
    show("absent", 0x3000u, 1, 1);
    show("device.hole", 0x00010015u, 256, 1);
    show("device.absent", 0x00013000u, 256, 1);
    show("device.none", 0x00010000u, 256, 1);
    show("device.zero", 0x00010107u, 0, 1);
    show("device.high", 0xFFFF0107u, 256, 1);
    SetLastError(MARK);
    line("null", (DWORD)mciGetErrorStringA(0x107u, NULL, 256));
    line("null.error", GetLastError());
    line("null.zero", (DWORD)mciGetErrorStringA(0x107u, NULL, 0));
    put("mcierror: end\r\n");
    ExitProcess(42);
}
