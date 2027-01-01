/*
 * 印刷の関数などを、印刷機でない DC (ビットマップを選ばないメモリ DC、画面の DC、NULL、ブラシのハンドル) に呼んだ答え。
 * 引数は固定の場面。
 */
#include "answer.h"
#include "gdi.h"

typedef struct {
    int size;
    const char *name;
    const char *output;
    const char *datatype;
    DWORD type;
} DOCINFOA;

IMPORT int WINAPI StartDocA(HDC dc, const DOCINFOA *info);
IMPORT int WINAPI StartPage(HDC dc);
IMPORT int WINAPI EndPage(HDC dc);
IMPORT int WINAPI EndDoc(HDC dc);
IMPORT int WINAPI AbortDoc(HDC dc);
IMPORT int WINAPI SetAbortProc(HDC dc, int(WINAPI *proc)(HDC, int));
IMPORT int WINAPI Escape(HDC dc, int code, int in_size, const char *in, void *out);
IMPORT int WINAPI ExtEscape(HDC dc, int code, int in_size, const char *in, int out_size, char *out);
IMPORT BOOL WINAPI GdiComment(HDC dc, UINT size, const BYTE *data);
IMPORT BOOL WINAPI SetDeviceGammaRamp(HDC dc, void *ramp);
IMPORT BOOL WINAPI ColorMatchToTarget(HDC dc, HDC target, DWORD action);
IMPORT HDC WINAPI ResetDCA(HDC dc, const void *mode);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);
IMPORT HDC WINAPI GetDC(HWND window);

static int WINAPI keep(HDC dc, int code) {
    (void)dc;
    (void)code;
    return 1;
}

static void all(HDC dc, HDC other) {
    static WORD ramp[3][256];
    static const BYTE note[4] = {1, 2, 3, 4};
    DOCINFOA info = {20, "t", NULL, NULL, 0};
    DWORD value = 8, out_value = 0x55555555u;
    int i;
    for (i = 0; i < 256; i++) {
        ramp[0][i] = ramp[1][i] = ramp[2][i] = (WORD)(i * 257);
    }
    ANSWER("startdoc", StartDocA(dc, &info));
    ANSWER("startdoc.null", StartDocA(dc, NULL));
    ANSWER("startpage", StartPage(dc));
    ANSWER("endpage", EndPage(dc));
    ANSWER("enddoc", EndDoc(dc));
    ANSWER("abortdoc", AbortDoc(dc));
    ANSWER("abortproc", SetAbortProc(dc, keep));
    ANSWER("abortproc.null", SetAbortProc(dc, NULL));
    /* QUERYESCSUPPORT (8) */
    ANSWER("escape.query", Escape(dc, 8, 4, (const char *)&value, NULL));
    ANSWER("escape.unknown", Escape(dc, 9999, 0, NULL, NULL));
    ANSWER("ext.query", ExtEscape(dc, 8, 4, (const char *)&value, 0, NULL));
    ANSWER("ext.unknown", ExtEscape(dc, 9999, 0, NULL, 4, (char *)&out_value));
    words(" out", &out_value, 1);
    ANSWER("comment", GdiComment(dc, 4, note));
    ANSWER("comment.empty", GdiComment(dc, 0, NULL));
    ANSWER("gamma", SetDeviceGammaRamp(dc, ramp));
    ANSWER("gamma.null", SetDeviceGammaRamp(dc, NULL));
    ANSWER("target.enable", ColorMatchToTarget(dc, other, 1));
    ANSWER("target.disable", ColorMatchToTarget(dc, other, 2));
    ANSWER("target.delete", ColorMatchToTarget(dc, other, 3));
    ANSWER("reset.null", (DWORD)(UINT)ResetDCA(dc, NULL));
}

/* QUERYESCSUPPORT で全部の番号を聞き、0 でない番号を書く。次に 0 から 4200 の番号を呼び、0 でない答えを書く。 */
static void sweep(HDC dc) {
    static DWORD in[64], got[256];
    int code;
    for (code = 0; code <= 0xFFFF; code++) {
        DWORD asked = (DWORD)code;
        int answer = Escape(dc, 8, 4, (const char *)&asked, NULL);
        if (answer != 0) {
            line("supported", asked);
            line(" answer", (DWORD)answer);
        }
    }
    for (code = 0; code <= 4200; code++) {
        int plain, extended;
        SetLastError(MARK);
        plain = Escape(dc, code, 0, NULL, got);
        if (plain != 0 || GetLastError() != MARK) {
            line("plain", (DWORD)code);
            line(" answer", (DWORD)plain);
            line(" error", GetLastError());
        }
        SetLastError(MARK);
        extended = ExtEscape(dc, code, 0, (const char *)in, sizeof(got), (char *)got);
        if (extended != 0 || GetLastError() != MARK) {
            line("extended", (DWORD)code);
            line(" answer", (DWORD)extended);
            line(" error", GetLastError());
        }
    }
}

void entry(void) {
    HDC memory, screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    memory = CreateCompatibleDC(NULL);
    screen = GetDC(NULL);
    put("== memory\r\n");
    all(memory, screen);
    put("== screen\r\n");
    all(screen, memory);
    put("== null\r\n");
    all(NULL, NULL);
    put("== brush\r\n");
    all((HDC)GetStockObject(0), memory);
    put("== sweep.memory\r\n");
    sweep(memory);
    put("== sweep.screen\r\n");
    sweep(screen);
    ExitProcess(42);
}
