/*
 * CoCreateInstance で WIC の工場を作る測定。COM を初期化していないスレッド、二つの CLSID、IID、CLSCTX、集約、参照の数、
 * 二度作ったときに同じものか、IID どうしのポインタの同じか、最後のエラーを書く。続けて、工場が作るそれぞれの物の IID の表
 * (照会の答えと、同じポインタか) と、初期化する前のメソッドの答えを書く。
 *
 * サーバを初めて載せた CoCreateInstance の最後のエラーは DLL の探し方の名残なので、その回だけは変わったかどうかを書く。
 */
#include "wic.h"

static void make(const char *name, int first, const GUID *clsid, void *outer, DWORD context, const GUID *iid) {
    void *object = FILL;
    HRESULT hr;
    DWORD error;
    SetLastError(MARK);
    hr = CoCreateInstance(clsid, outer, context, iid, &object);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" out=");
    put_hex(placed(object));
    put(" error=");
    put_hex(first ? error != MARK : error);
    put("\r\n");
    if (hr == 0) {
        line("  references", references(object));
        line("  release", RELEASE(object));
    }
    SetLastError(MARK);
}

static void *created(const char *name, void *wic, DWORD slot) {
    void *object = FILL;
    show(name, CALL1(wic, slot, &object));
    show("  null", CALL1(wic, slot, NULL));
    ask(name, object);
    return object;
}

/* 初期化する前の IWICBitmapSource のメソッド。 */
static void before(void *source) {
    DWORD pixels[4] = {FILLED, FILLED, FILLED, FILLED};
    describe("  before", source);
    show("  copy", CALL4(source, COPY_PIXELS, NULL, 4, 16, pixels));
    line("  pixels", pixels[0]);
}

void entry(void) {
    void *wic, *second = NULL, *object, *palette = NULL;
    BOOL can = 7;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    make("uninitialized", 0, &CLSID_WIC1, NULL, 1, &IID_WICFACTORY);
    line("initialize", (DWORD)CoInitialize(NULL));
    make("first", 1, &CLSID_WIC1, NULL, 1, &IID_WICFACTORY);
    make("again", 0, &CLSID_WIC1, NULL, 1, &IID_WICFACTORY);
    make("first.factory2", 0, &CLSID_WIC1, NULL, 1, &IID_FACTORY2);
    make("first.unknown", 0, &CLSID_WIC1, NULL, 1, &IID_UNKNOWN);
    make("first.source", 0, &CLSID_WIC1, NULL, 1, &IID_SOURCE);
    make("second", 0, &CLSID_WIC2, NULL, 1, &IID_WICFACTORY);
    make("second.factory2", 0, &CLSID_WIC2, NULL, 1, &IID_FACTORY2);
    make("second.source", 0, &CLSID_WIC2, NULL, 1, &IID_SOURCE);
    make("local_server", 0, &CLSID_WIC1, NULL, 4, &IID_WICFACTORY);
    make("any", 0, &CLSID_WIC1, NULL, 23, &IID_WICFACTORY);
    CoCreateInstance(&CLSID_WIC1, NULL, 1, &IID_WICFACTORY, &wic);
    make("aggregate", 0, &CLSID_WIC1, wic, 1, &IID_WICFACTORY);
    make("aggregate.unknown", 0, &CLSID_WIC1, wic, 1, &IID_UNKNOWN);
    CoCreateInstance(&CLSID_WIC1, NULL, 1, &IID_WICFACTORY, &second);
    line("twice.same", wic == second);
    RELEASE(second);
    SetLastError(MARK);
    ask("wic", wic);
    show("query.null", QUERY(wic, &IID_WICFACTORY, NULL));

    palette = created("palette", wic, NEW_PALETTE);

    object = created("converter", wic, NEW_CONVERTER);
    before(object);
    show("  palette", CALL1(object, COPY_PALETTE, palette));
    show("  can", CALL3(object, CAN_CONVERT, &formats[F_BGRA].guid, &formats[F_BGR24].guid, &can));
    line("  can.value", (DWORD)can);
    line("  release", RELEASE(object));

    object = created("clipper", wic, NEW_CLIPPER);
    before(object);
    show("  palette", CALL1(object, COPY_PALETTE, palette));
    line("  release", RELEASE(object));

    object = created("flip", wic, NEW_FLIP);
    before(object);
    show("  palette", CALL1(object, COPY_PALETTE, palette));
    line("  release", RELEASE(object));

    object = created("scaler", wic, NEW_SCALER);
    before(object);
    show("  palette", CALL1(object, COPY_PALETTE, palette));
    line("  release", RELEASE(object));

    line("palette.last", RELEASE(palette));
    line("wic.last", RELEASE(wic));
    line("last.error", GetLastError());
    CoUninitialize();
    ExitProcess(42);
}
