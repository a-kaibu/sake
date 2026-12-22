#include "dwrite.h"
typedef HRESULT(WINAPI *SUBSTITUTE)(void *self, DWORD method, const WCHAR *locale, DWORD ignore, void **got);
typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);
typedef HRESULT(WINAPI *CUSTOM0)(void *self, DWORD gamma, DWORD contrast, DWORD level, DWORD geometry, DWORD mode, void **got);
typedef HRESULT(WINAPI *CUSTOM3)(void *self, DWORD gamma, DWORD contrast, DWORD gray, DWORD level, DWORD geometry, DWORD mode, DWORD fit, void **got);
static const WCHAR AR[] = {'A',0}, X[] = {'x',0}, NOT[] = {'a',' ','b',0}, JA[] = {'j','a',0}, LOOSE[]={'a','a','-','b',0};
static void *fs[2];
static void step(const char *s) {
    for (; *s; s++) {
        void *got = (void *)MARK; void *f = fs[0]; HRESULT hr = 1; char n[2]; 
        n[0] = *s; n[1] = 0;
        SetLastError(MARK);
        switch (*s) {
        case 'N': hr = DWriteCreateFactory(1, &IID_FACTORY, &fs[1]); got = fs[1]; break;
        case 'S': hr = DWriteCreateFactory(0, &IID_FACTORY, &got); break;
        case 't': hr = DWriteCreateFactory(2, &IID_FACTORY, &got); break;
        case 'o': hr = DWriteCreateFactory(1, &IID_OTHER, &got); break;
        case 'q': hr = SLOT(f, 0, QIFN)(f, &IID_OTHER, &got); break;
        case 'x': hr = SLOT(f, 22, SUBSTITUTE)(f, 0, X, 0, &got); break;
        case 'n': hr = SLOT(f, 22, SUBSTITUTE)(f, 1, NOT, 0, &got); break;
        case 'j': hr = SLOT(f, 22, SUBSTITUTE)(f, 0, JA, 0, &got); break;
        case 'l': hr = SLOT(f, 22, SUBSTITUTE)(f, 1, LOOSE, 0, &got); break;
        case '9': hr = SLOT(f, 22, SUBSTITUTE)(f, 9, JA, 0, &got); break;
        case 'F': hr = SLOT(f, 15, CREATEFORMAT)(f, AR, NULL, 400, 0, 5, F_ONE, JA, &got); break;
        case 'G': hr = SLOT(fs[1], 15, CREATEFORMAT)(fs[1], AR, NULL, 400, 0, 5, F_ONE, JA, &got); break;
        case 'w': hr = SLOT(f, 15, CREATEFORMAT)(f, AR, NULL, 0, 0, 5, F_ONE, JA, &got); break;
        case 'b': hr = SLOT(f, 15, CREATEFORMAT)(f, AR, NULL, 400, 0, 5, F_ONE, NOT, &got); break;
        case 'z': hr = SLOT(f, 15, CREATEFORMAT)(f, AR, NULL, 400, 0, 5, 0, JA, &got); break;
        case 'C': hr = SLOT(f, 12, CUSTOM0)(f, F_ONE, F_ONE, F_ONE, 0, 0, &got); break;
        case 'D': hr = SLOT(fs[1], 12, CUSTOM0)(fs[1], F_ONE, F_ONE, F_ONE, 0, 0, &got); break;
        case '3': hr = SLOT(f, 32, CUSTOM3)(f, F_ONE, F_ONE, F_ONE, F_ONE, 0, 0, 0, &got); break;
        case 'c': hr = SLOT(f, 12, CUSTOM0)(f, 0, F_ONE, F_ONE, 0, 0, &got); break;
        case 'P': hr = SLOT(f, 10, OUTFN)(f, &got); break;
        }
        made(n, hr, got);
    }
}
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    made("start", DWriteCreateFactory(1, &IID_FACTORY, &fs[0]), fs[0]);
    step(STEPS);
    ExitProcess(42);
}
