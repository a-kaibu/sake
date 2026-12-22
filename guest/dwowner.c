/*
 * DirectWrite のオブジェクトと工場の参照の縦断シナリオ。体験版は工場を先に放し、作ったオブジェクトを後で放す。
 *
 * 独立した工場 (DWRITE_FACTORY_TYPE_ISOLATED) の参照の数を、IDWriteTextFormat・IDWriteRenderingParams・
 * IDWriteNumberSubstitution を作った後と放した後、出力先が NULL で例外になった作成の後、断られた作成の後に数える。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **format);
typedef HRESULT(WINAPI *CREATEPARAMS)(void *self, void **params);
typedef HRESULT(WINAPI *CREATESUBSTITUTION)(void *self, DWORD method, const WCHAR *locale, BOOL ignore, void **substitution);

static void *factory;
static const WCHAR FAMILY[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR LOCALE[] = {'e', 'n', '-', 'U', 'S', 0};

static void owners(const char *name) {
    DWORD added = add_ref(factory);
    put(name);
    put(" add=");
    put_hex(added);
    put(" release=");
    put_hex(release(factory));
    put("\r\n");
}

static HRESULT format_of(DWORD weight, void **got) {
    return SLOT(factory, 15, CREATEFORMAT)(factory, FAMILY, NULL, weight, 0, 5, 0x41800000u, LOCALE, got);
}
static HRESULT params_of(void **got) { return SLOT(factory, 10, CREATEPARAMS)(factory, got); }
static HRESULT substitution_of(DWORD method, void **got) {
    return SLOT(factory, 22, CREATESUBSTITUTION)(factory, method, LOCALE, 0, got);
}

static void format_null(void) { result("format null", format_of(400, NULL)); }
static void format_null_bad(void) { result("format null bad", format_of(0, NULL)); }
static void params_null(void) { result("params null", params_of(NULL)); }
static void substitution_null(void) { result("substitution null", substitution_of(0, NULL)); }
static void substitution_null_bad(void) { result("substitution null bad", substitution_of(9, NULL)); }

/* 種類 `type` の工場 (0 は共有、1 は独立)。 */
static void scenario(DWORD type) {
    void *first = NULL;
    void *second = NULL;
    void *unknown = NULL;
    line("type", type);
    line("factory", (DWORD)DWriteCreateFactory(type, &IID_FACTORY, &factory));
    owners("alone");
    line("format", (DWORD)format_of(400, &first));
    owners("format");
    line("format second", (DWORD)format_of(700, &second));
    owners("format second");
    line("format add", add_ref(first));
    owners("format add");
    line("format release", release(first));
    line("format release", release(first));
    owners("format release");
    line("format second release", release(second));
    owners("format second release");
    line("format bad", (DWORD)format_of(0, &first));
    owners("format bad");
    line("params", (DWORD)params_of(&first));
    owners("params");
    line("params release", release(first));
    owners("params release");
    line("substitution", (DWORD)substitution_of(0, &first));
    owners("substitution");
    line("substitution release", release(first));
    owners("substitution release");
    line("substitution bad", (DWORD)substitution_of(9, &first));
    owners("substitution bad");
    guarded("params null", params_null);
    owners("params null");
    guarded("substitution null", substitution_null);
    owners("substitution null");
    guarded("substitution null bad", substitution_null_bad);
    owners("substitution null bad");
    guarded("format null", format_null);
    owners("format null");
    guarded("format null bad", format_null_bad);
    owners("format null bad");
    line("format", (DWORD)format_of(400, &first));
    line("factory release", release(factory));
    line("format unknown", (DWORD)SLOT(first, 0, QIFN)(first, &IID_UNKNOWN, &unknown));
    line("format release", release(first));
    line("format unknown release", release(unknown));
}

/* 共有の工場を使う人が全て放した後の、もう一度作った共有の工場と、二つの独立の工場の形式。 */
static void factories(void) {
    void *first = NULL;
    void *second = NULL;
    void *other = NULL;
    line("shared again", (DWORD)DWriteCreateFactory(0, &IID_FACTORY, &factory));
    owners("shared again");
    line("shared release", release(factory));
    line("isolated", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &other));
    line("isolated", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    line("format", (DWORD)format_of(400, &first));
    owners("own format");
    put("other");
    line(" add", add_ref(other));
    line("other release", release(other));
    line("other format", (DWORD)SLOT(other, 15, CREATEFORMAT)(other, FAMILY, NULL, 400, 0, 5, 0x41800000u, LOCALE, &second));
    owners("other format");
    line("other release", release(other));
    line("other format release", release(second));
    line("format release", release(first));
    owners("no format");
    line("release", release(factory));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwowner: start\r\n");
    scenario(1);
    scenario(0);
    factories();
    put("dwowner: done\r\n");
    ExitProcess(42);
}
