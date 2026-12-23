/*
 * ダイアログのテンプレートの日本語の書体の名前と、作ったフォントの論理フォント (LOGFONTA) の幅の種類。体験版 206195984562 の
 * ダイアログの書体は「ＭＳ Ｐゴシック」9 ポイント。日本語版 Windows (932) で測る。ダイアログは見せず、WM_INITDIALOG の中で終える。
 */
#include "out.h"
#include "gdi.h"
#include "user.h"

typedef struct {
    LONG height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family;
    char face[32];
} LOGFONTA;

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, const char *name, HWND owner, LRESULT(WINAPI *proc)(HWND, UINT, WPARAM, LPARAM), LPARAM value);
IMPORT BOOL WINAPI EndDialog(HWND dialog, LRESULT value);

#define WM_INITDIALOG 0x0110
#define WM_GETFONT 0x0031

static LRESULT WINAPI proc(HWND dialog, UINT message, WPARAM wparam, LPARAM lparam) {
    LOGFONTA logical;
    int i;
    (void)wparam;
    if (message != WM_INITDIALOG) {
        return 0;
    }
    put((const char *)lparam);
    put(" height=");
    put_hex((DWORD)GetObjectA((HGDIOBJ)SendMessageA(dialog, WM_GETFONT, 0, 0), sizeof logical, &logical));
    put(",");
    put_hex((DWORD)logical.height);
    put(" weight=");
    put_hex((DWORD)logical.weight);
    put(" charset=");
    put_hex(logical.char_set);
    put(" pitch=");
    put_hex(logical.pitch_and_family);
    put(" face=");
    for (i = 0; i < 32 && logical.face[i] != 0; i++) {
        put(" ");
        put_hex((unsigned char)logical.face[i]);
    }
    put("\r\n");
    EndDialog(dialog, 7);
    return 1;
}

void entry(void) {
    static const char *const FORMS[] = {
        "OLDUI", "OLDSHELLUI", "EXPLAINUI", "EXUI",
        "OLDPG", "OLDSHELLPG", "EXPLAINPG", "EXPG",
        "OLDPGJA", "OLDSHELLPGJA", "EXPLAINPGJA", "EXPGJA",
        "OLDGOTHIC", "OLDSHELLGOTHIC", "EXPLAINGOTHIC", "EXGOTHIC",
        "OLDGOTHICJA", "OLDSHELLGOTHICJA", "EXPLAINGOTHICJA", "EXGOTHICJA",
    };
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgpitch: start\r\n");
    for (i = 0; i < 20; i++) {
        DialogBoxParamA(GetModuleHandleA(NULL), FORMS[i], NULL, proc, (LPARAM)FORMS[i]);
    }
    put("dlgpitch: end\r\n");
    ExitProcess(42);
}
