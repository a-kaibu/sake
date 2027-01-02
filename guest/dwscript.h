/*
 * IDWriteTextAnalyzer::AnalyzeScript の受け手と呼び出し (dwscr.c と dwsct.h で使う)。
 */
#include "dwsource.h"

typedef HRESULT(WINAPI *ANALYZERFN)(void *self, void **got);
typedef HRESULT(WINAPI *ANALYZEFN)(void *self, void *source, DWORD position, DWORD length, void *sink);

static void *analyzer;

static HRESULT sink_failing;
static BOOL sink_shown;

static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **out_) {
    (void)self, (void)iid;
    add("  sink query");
    flush();
    *out_ = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_count(void *self) {
    (void)self;
    add("  sink reference");
    flush();
    return 1;
}
typedef struct {
    unsigned short script;
    unsigned short pad;
    DWORD shapes;
} SCRIPT;
static unsigned short script_of[70000];
static unsigned char shape_of[70000];
static HRESULT WINAPI sink_script(void *self, DWORD position, DWORD length, const SCRIPT *a) {
    DWORD i;
    (void)self;
    if (sink_shown) {
        add_field("  run ", position);
        add_field(" ", length);
        add_field(" script=", a->script);
        add_field(" shapes=", a->shapes);
        flush();
    }
    for (i = 0; i < length && position + i < 70000; i++) {
        script_of[position + i] = a->script;
        shape_of[position + i] = (unsigned char)a->shapes;
    }
    return sink_failing;
}
static HRESULT WINAPI sink_unused(void *self, DWORD position, DWORD length, const void *a) {
    (void)self, (void)position, (void)length, (void)a;
    add("  sink unused");
    flush();
    return 0;
}
static const void *const SINK_METHODS[] = {(const void *)sink_query, (const void *)sink_count, (const void *)sink_count, (const void *)sink_script, (const void *)sink_unused, (const void *)sink_unused, (const void *)sink_unused};
static const void *const *sink = SINK_METHODS;

static HRESULT analyze(const WCHAR *string, DWORD total, DWORD position, DWORD length) {
    source_text = string;
    source_length = total;
    source_locale = (const WCHAR *)L"en-us";
    return SLOT(analyzer, 3, ANALYZEFN)(analyzer, (void *)&source, position, length, (void *)&sink);
}
