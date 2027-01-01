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
    {
        static const DWORD asked[] = {8, 0x100, 0xC01, 9999};
        static const int codes[] = {9999, 0x201};
        DWORD buffer[4];
        int a, j;
        for (a = 0; a < 4; a++) {
            line("asked", asked[a]);
            ANSWER(" escape", Escape(dc, 8, 4, (const char *)&asked[a], NULL));
            ANSWER(" ext", ExtEscape(dc, 8, 4, (const char *)&asked[a], 0, NULL));
        }
        for (a = 0; a < 2; a++) {
            for (j = 0; j < 4; j++) {
                buffer[j] = 0x55555555u;
            }
            line("code", (DWORD)codes[a]);
            ANSWER(" with.input", Escape(dc, codes[a], 4, (const char *)&asked[0], buffer));
            words(" buffer", buffer, 4);
            ANSWER(" ext.out", ExtEscape(dc, codes[a], 4, (const char *)&asked[0], 13, (char *)buffer));
            words(" buffer", buffer, 4);
        }
    }
    ANSWER("comment", GdiComment(dc, 4, note));
    ANSWER("comment.empty", GdiComment(dc, 0, NULL));
    ANSWER("gamma", SetDeviceGammaRamp(dc, ramp));
    ANSWER("gamma.null", SetDeviceGammaRamp(dc, NULL));
    ANSWER("target.enable", ColorMatchToTarget(dc, other, 1));
    ANSWER("target.disable", ColorMatchToTarget(dc, other, 2));
    ANSWER("target.delete", ColorMatchToTarget(dc, other, 3));
    ANSWER("reset.null", (DWORD)(UINT)ResetDCA(dc, NULL));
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
    ExitProcess(42);
}
