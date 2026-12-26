/*
 * guest/crt/msvcrt の except.c と x86 の C++ の例外 (cxxshared.c・cxx.c) の証明 (CBMC)。ビルドする DLL と同じ関数を取り込み、アセンブリの部品 (枠の中で呼ぶ・
 * 巻き戻す・飛ぶ) と kernel32 の関数だけを、呼ばれ方を記録するものに置き換える。例外の起きない道筋を確かめるので、__try は本体だけを
 * 通る。起きる道筋は guest/crtexcept.c と guest/cxx.c の実測と比べる。
 */
#define __declspec(mark)
#define __stdcall
#define __cdecl
#define __thiscall
#define __try if (1)
#define __except(answer) else if (answer)
#define _exception_code() 0u
#include "../msvcrt/internal.h"
/* 合図の番号だけを使う (signal.c は startup.c の変数を読む)。異常な終わりは下で置き換える。 */
#include "../msvcrt/startup.c"
#define abort signal_abort
#include "../msvcrt/signal.c"
#undef abort
#include "../msvcrt/except.c"
#include "../msvcrt/cxxshared.c"
#include "../msvcrt/cxx.c"

DWORD nondet_dword(void);
int nondet_int(void);
_Bool nondet_flag(void);
char nondet_char(void);

/* 段・状態・catch の番号を、本体や式の番地の代わりにする印。 */
#define TABLE 4
static char filters[TABLE];
static char bodies[TABLE];

/* 枠の中で呼ばれた本体の番号の列と、式ごとの答え。 */
static int ran[TABLE];
static int ran_count;
static int answers[TABLE];
static void *expected_ebp;

int call_in_frame(void *body, void *ebp) {
    int i;
    __CPROVER_assert(ebp == expected_ebp, "関数の枠を渡す");
    for (i = 0; i < TABLE; i++) {
        if (body == &filters[i]) {
            return answers[i];
        }
        if (body == &bodies[i]) {
            __CPROVER_assert(ran_count < TABLE, "本体は一度ずつ呼ぶ");
            ran[ran_count++] = i;
            return 0;
        }
    }
    __CPROVER_assert(0, "表に無い所は呼ばない");
    return 0;
}

static void *unwound_to;
static int unwind_calls;

void unwind_frames(void *target, ExceptionRecord *record) {
    (void)record;
    unwound_to = target;
    unwind_calls++;
}

/* 終わるはずの所でだけ終わる。 */
static int may_abort;

void abort(void) {
    __CPROVER_assert(may_abort, "異常な終わりはしない");
    __CPROVER_assume(0);
}

static ThreadData data;

ThreadData *thread_data(void) {
    return &data;
}

/* 表の番号 from から stop (含まない) まで外へ辿り、filter の無い段か本体のある状態を順に並べる。 */
static int wanted[TABLE];
static int wanted_count;

static void check_ran(void) {
    int i;
    __CPROVER_assert(ran_count == wanted_count, "抜ける本体の数");
    for (i = 0; i < wanted_count; i++) {
        __CPROVER_assert(ran[i] == wanted[i], "本体は内側から順に呼ぶ");
    }
}

/* ---- _except_handler3 ---- */

static Scope scopes[TABLE];
static TryFrame *try_frame;
static int chosen;

static void want_scopes(int from, int stop) {
    while (from != NO_LEVEL && from != stop) {
        if (scopes[from].filter == NULL) {
            wanted[wanted_count++] = from;
        }
        from = scopes[from].outer;
    }
}

void enter_body(void *body, void *ebp) {
    __CPROVER_assert(chosen != NO_LEVEL && body == &bodies[chosen], "初めに正の答えを返した段の本体へ入る");
    __CPROVER_assert(ebp == expected_ebp, "関数の枠で入る");
    __CPROVER_assert(unwind_calls == 1 && unwound_to == try_frame, "この関数まで巻き戻してから入る");
    __CPROVER_assert(try_frame->level == scopes[chosen].outer, "今の段は入った段の外側");
    check_ran();
    __CPROVER_assume(0);
}

/* 段の表の任意の入れ子で、式を内側から順に聞き、答えのとおりに続けるか、探し続けるか、入る。巻き戻しでは __finally を全て呼ぶ。 */
/* cbmc::proof unwind(5) */
void crt_except_handler_scopes(void) {
    struct {
        void *space;
        TryFrame frame;
    } stack;
    ExceptionRecord record = {0};
    int level;
    int i;
    int start = nondet_int();
    int resumes = 0;
    int answer;
    __CPROVER_assume(start >= NO_LEVEL && start < TABLE);
    for (i = 0; i < TABLE; i++) {
        scopes[i].outer = nondet_int();
        __CPROVER_assume(scopes[i].outer >= NO_LEVEL && scopes[i].outer < i);
        scopes[i].filter = nondet_flag() ? NULL : (int (*)(void))(void *)&filters[i];
        scopes[i].body = &bodies[i];
        answers[i] = nondet_int();
    }
    stack.frame.scopes = scopes;
    stack.frame.level = start;
    try_frame = &stack.frame;
    expected_ebp = &stack.frame.ebp;
    /* 投げた C++ の物の片付けは crt_cxx_destroys_thrown。 */
    record.code = nondet_dword();
    __CPROVER_assume(record.code != CXX_EXCEPTION);
    record.flags = nondet_dword();
    chosen = NO_LEVEL;
    if ((record.flags & EXCEPTION_UNWIND) != 0) {
        want_scopes(start, NO_LEVEL);
    } else {
        for (level = start; level != NO_LEVEL; level = scopes[level].outer) {
            if (scopes[level].filter != NULL && answers[level] != 0) {
                resumes = answers[level] < 0;
                chosen = resumes ? NO_LEVEL : level;
                break;
            }
        }
        if (chosen != NO_LEVEL) {
            want_scopes(start, chosen);
        }
    }
    answer = _except_handler3(&record, &stack.frame, NULL, NULL);
    __CPROVER_assert(chosen == NO_LEVEL, "正の答えなら戻らない");
    __CPROVER_assert(answer == (resumes ? CONTINUE_EXECUTION : CONTINUE_SEARCH), "負の答えだけが続ける");
    __CPROVER_assert(unwind_calls == 0, "入らないなら巻き戻さない");
    __CPROVER_assert((record.flags & EXCEPTION_UNWIND) != 0 ? stack.frame.level == NO_LEVEL : stack.frame.level == start, "今の段");
    check_ran();
}

/* ---- _XcptFilter ---- */

static int signalled_number;
static int signalled_detail;
static int signalled_calls;

static void on_signal(int number) {
    signalled_number = number;
    signalled_calls++;
}

/* SIGFPE の関数だけは、計算の誤りの番号も受け取る。 */
static void on_float(int number, int detail) {
    signalled_detail = detail;
    on_signal(number);
}

/* float.h の _FPE_* の番号。 */
static int float_detail(DWORD code) {
    switch (code) {
    case 0xC000008Du:
        return 0x82;
    case 0xC000008Eu:
        return 0x83;
    case 0xC000008Fu:
        return 0x86;
    case 0xC0000090u:
        return 0x81;
    case 0xC0000091u:
        return 0x84;
    case 0xC0000092u:
        return 0x8A;
    default:
        return 0x85;
    }
}

static int filter_action(DWORD code) {
    switch (code) {
    case 0xC0000005u:
        return ACTION_SEGV;
    case 0xC000001Du:
        return ACTION_ILL;
    case 0xC0000096u:
        return ACTION_PRIVILEGED;
    case 0xC000008Du:
    case 0xC000008Eu:
    case 0xC000008Fu:
    case 0xC0000090u:
    case 0xC0000091u:
    case 0xC0000092u:
    case 0xC0000093u:
        return ACTION_FPE;
    default:
        return -1;
    }
}

/* 全ての例外の番号と、関数の三つの置き方 (既定・無視・関数)。 */
/* cbmc::proof unwind(11) */
void crt_xcpt_filter_signals(void) {
    static const int numbers[ACTION_COUNT] = {SIGFPE, SIGILL, SIGILL, SIGSEGV};
    const Handler placed[ACTION_COUNT] = {(Handler)(void *)on_float, on_signal, on_signal, on_signal};
    ExceptionPointers pointers;
    Handler before[ACTION_COUNT];
    DWORD code = nondet_dword();
    int action = filter_action(code);
    int answer;
    int i;
    for (i = 0; i < ACTION_COUNT; i++) {
        before[i] = nondet_flag() ? SIG_DFL : nondet_flag() ? SIG_IGN : placed[i];
        data.actions[i] = before[i];
    }
    answer = _XcptFilter(code, &pointers);
    __CPROVER_assert(answer == (action < 0 || before[action] == SIG_DFL ? CONTINUE_SEARCH_FILTER : CONTINUE_EXECUTION_FILTER), "合図にならないか既定なら探し続ける");
    __CPROVER_assert(signalled_calls == (action >= 0 && before[action] == placed[action]), "置いた関数だけを一度呼ぶ");
    __CPROVER_assert(signalled_calls == 0 || signalled_number == numbers[action], "合図の番号");
    __CPROVER_assert(signalled_calls == 0 || action != ACTION_FPE || signalled_detail == float_detail(code), "計算の誤りの番号");
    __CPROVER_assert(data.pointers == NULL, "例外の情報は呼ぶ間だけ");
    for (i = 0; i < ACTION_COUNT; i++) {
        __CPROVER_assert(data.actions[i] == (i == action && before[i] == placed[i] ? SIG_DFL : before[i]), "呼んだ関数の所だけを既定に戻す");
    }
}

/* ---- _CxxThrowException・_purecall・terminate・type_info ---- */

static DWORD raised_code;
static DWORD raised_flags;
static DWORD raised_count;
static DWORD raised_words[3];
static int raised_calls;

void RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments) {
    DWORD i;
    raised_code = code;
    raised_flags = flags;
    raised_count = count;
    for (i = 0; i < count && i < 3; i++) {
        raised_words[i] = arguments[i];
    }
    raised_calls++;
}

/* 投げる記録は、番号・続けられない印・印の番号・物・型の情報。 */
/* cbmc::proof unwind(5) */
void crt_cxx_throw_raises(void) {
    ThrowInfo info;
    const ThrowInfo *given = nondet_flag() ? NULL : &info;
    DWORD object = nondet_dword();
    info.attributes = nondet_dword();
    throw_exception((void *)object, given);
    __CPROVER_assert(raised_calls == 1 && raised_code == 0xE06D7363u && raised_flags == 1 && raised_count == 3, "C++ の例外を一度起こす");
    __CPROVER_assert(raised_words[0] == (given != NULL && (info.attributes & 8u) != 0 ? 0x01994000u : 0x19930520u), "印の番号");
    __CPROVER_assert(raised_words[1] == object && raised_words[2] == (DWORD)given, "投げた物と型の情報");
}

/* 範囲: msvcrt の _purecall (CBMC)。引数は無い。 */
/* cbmc::proof unwind(5) */
void crt_purecall_raises(void) {
    _purecall();
    __CPROVER_assert(raised_calls == 1 && raised_code == 0xC0000002u && raised_flags == 1 && raised_count == 0, "引数の無い、続けられない例外を一度起こす");
}

/* 範囲: msvcrt の terminate (CBMC)。引数は無い。 */
/* cbmc::proof unwind(5) */
void crt_terminate_never_returns(void) {
    may_abort = 1;
    terminate();
    __CPROVER_assert(0, "terminate は戻らない");
}

static void *freed;
static int free_calls;

void free(void *p) {
    freed = p;
    free_calls++;
}

/* 範囲: msvcrt の type_info のデストラクタ (CBMC)。任意の名前の番地。 */
/* cbmc::proof unwind(5) */
void crt_type_info_frees_its_name(void) {
    TypeInfo type;
    void *name = (void *)nondet_dword();
    type.vftable = NULL;
    type.plain_name = name;
    type_info_destroy(&type);
    __CPROVER_assert(type.vftable == type_info_table, "type_info の表を置く");
    __CPROVER_assert(free_calls == 1 && freed == name, "名前だけを一度解放する");
}

/* ---- __CxxFrameHandler ---- */

static void *destroyed;
static int destroy_calls;

static void destroy_object(void *self) {
    destroyed = self;
    destroy_calls++;
}

/* 投げた物の片付けは、C++ の例外の記録の、片付ける関数のある物だけを一度片付ける。 */
/* cbmc::proof unwind(5) */
void crt_cxx_destroys_thrown(void) {
    ThrowInfo thrown = {0};
    ExceptionRecord record = {0};
    int object;
    int known;
    thrown.destroy = nondet_flag() ? NULL : (void *)destroy_object;
    record.code = nondet_dword();
    record.params = nondet_dword();
    record.info[0] = nondet_dword();
    record.info[1] = (__UINTPTR_TYPE__)&object;
    record.info[2] = nondet_flag() ? 0 : (__UINTPTR_TYPE__)&thrown;
    known = record.code == 0xE06D7363u && record.params == 3 &&
            (record.info[0] == 0x19930520u || record.info[0] == 0x19930521u || record.info[0] == 0x19930522u || record.info[0] == 0x01994000u);
    destroy_thrown(&record);
    __CPROVER_assert(destroy_calls == (known && record.info[2] != 0 && thrown.destroy != NULL), "片付ける物だけを一度片付ける");
    __CPROVER_assert(destroy_calls == 0 || destroyed == &object, "投げた物を片付ける");
}

static Unwind unwinds[TABLE];

/* 任意の後始末の表で、任意の状態からの巻き戻しは、外側へ順に全ての後始末を一度ずつ呼び、-1 にする。 */
/* cbmc::proof unwind(5) */
void crt_cxx_unwinds_states(void) {
    CxxFrame frame;
    FunctionInfo info = {0};
    ExceptionRecord record = {0};
    int state = nondet_int();
    int i;
    __CPROVER_assume(state >= NO_STATE && state < TABLE);
    for (i = 0; i < TABLE; i++) {
        unwinds[i].outer = nondet_int();
        __CPROVER_assume(unwinds[i].outer >= NO_STATE && unwinds[i].outer < i);
        unwinds[i].action = nondet_flag() ? NULL : &bodies[i];
    }
    info.magic = CXX_MAGIC;
    info.states = TABLE;
    info.unwinds = unwinds;
    record.code = nondet_dword();
    record.flags = nondet_dword() | (nondet_flag() ? EXCEPTION_UNWINDING : EXCEPTION_EXIT_UNWIND);
    frame.state = state;
    expected_ebp = &frame.ebp;
    for (i = state; i != NO_STATE; i = unwinds[i].outer) {
        if (unwinds[i].action != NULL) {
            wanted[wanted_count++] = i;
        }
    }
    __CPROVER_assert(cxx_frame_handler(&info, &record, &frame) == CONTINUE_SEARCH, "巻き戻しを続ける");
    __CPROVER_assert(frame.state == NO_STATE, "全ての状態を抜けた");
    check_ran();
}

/* 選ばれるはずの catch の本体。 */
static void *wanted_body;

void *call_body(void *body, void *ebp, void **called) {
    (void)called;
    __CPROVER_assert(ebp == expected_ebp, "関数の枠で入る");
    __CPROVER_assert(body == wanted_body, "表の順で初めに合う catch に入る");
    __CPROVER_assume(0);
    return NULL;
}

void abandon_body(void *called) {
    (void)called;
    __CPROVER_assert(0, "本体の外では投げ直さない");
    __CPROVER_assume(0);
}

void continue_at(void *address, void *esp, void *ebp) {
    (void)address;
    (void)esp;
    (void)ebp;
    __CPROVER_assert(0, "本体の前に続けない");
    __CPROVER_assume(0);
}

#define TRIES 2
#define CATCHES 2

/* 名札のバイトの並び: 表と、作った名前の番地の後に、0 で終わる二文字までの名前。 */
#define NAME_AT 8
typedef char Named[NAME_AT + 3];

static int named_same(const char *a, const char *b) {
    return a[NAME_AT] == b[NAME_AT] && (a[NAME_AT] == 0 || a[NAME_AT + 1] == b[NAME_AT + 1]);
}

/* 二文字までの名前の型の、任意の修飾の投げ方と受け方。C++ の例外は、状態を囲む try の、名前が同じで修飾を落とさない (参照だけの型は
 * 参照で受ける) 初めの catch が受ける。C++ の外の例外は、C++ だけの印の無い catch (...) だけが受ける。 */
/* cbmc::proof unwind(5) */
void crt_cxx_selects_the_first_catch(void) {
    struct {
        void *esp;
        CxxFrame frame;
    } stack;
    Named names[2];
    int named[TRIES][CATCHES];
    CatchableType type = {0};
    CatchableTypes types;
    ThrowInfo thrown = {0};
    FunctionInfo info = {0};
    ExceptionRecord record = {0};
    Try tries[TRIES];
    Catch catches[TRIES][CATCHES];
    int is_cxx_exception = nondet_flag();
    int object;
    int i;
    int j;
    for (i = 0; i < 2; i++) {
        names[i][NAME_AT] = nondet_char();
        names[i][NAME_AT + 1] = nondet_char();
        names[i][NAME_AT + 2] = 0;
    }
    type.properties = nondet_dword();
    type.type = (const TypeInfo *)(const void *)names[0];
    types.count = 1;
    types.types[0] = &type;
    thrown.attributes = nondet_dword();
    thrown.types = &types;
    if (is_cxx_exception) {
        record.code = CXX_EXCEPTION;
        record.params = 3;
        record.info[0] = CXX_MAGIC;
        record.info[1] = (__UINTPTR_TYPE__)&object;
        record.info[2] = (__UINTPTR_TYPE__)&thrown;
    } else {
        record.code = nondet_dword();
        __CPROVER_assume(record.code != CXX_EXCEPTION && record.code != BREAKPOINT_EXCEPTION);
    }
    stack.frame.state = nondet_int();
    __CPROVER_assume(stack.frame.state >= NO_STATE && stack.frame.state < TABLE);
    expected_ebp = &stack.frame.ebp;
    for (i = 0; i < TRIES; i++) {
        tries[i].low = nondet_int();
        tries[i].high = nondet_int();
        __CPROVER_assume(tries[i].low >= 0 && tries[i].low <= tries[i].high && tries[i].high < TABLE - 1);
        tries[i].catch_high = tries[i].high + 1;
        tries[i].count = CATCHES;
        tries[i].catches = catches[i];
        for (j = 0; j < CATCHES; j++) {
            catches[i][j].adjectives = nondet_dword();
            named[i][j] = nondet_int();
            __CPROVER_assume(named[i][j] >= -1 && named[i][j] < 2);
            catches[i][j].type = named[i][j] < 0 ? NULL : (const TypeInfo *)(const void *)names[named[i][j]];
            catches[i][j].object = 0;
            catches[i][j].body = &catches[i][j];
        }
    }
    for (i = 0; i < TABLE; i++) {
        unwinds[i].outer = i - 1;
        unwinds[i].action = NULL;
    }
    info.magic = CXX_MAGIC;
    info.states = TABLE;
    info.unwinds = unwinds;
    info.try_count = TRIES;
    info.tries = tries;
    for (i = TRIES - 1; i >= 0; i--) {
        for (j = CATCHES - 1; j >= 0; j--) {
            const Catch *handler = &catches[i][j];
            int covered = tries[i].low <= stack.frame.state && stack.frame.state <= tries[i].high;
            int all = named[i][j] < 0 || names[named[i][j]][NAME_AT] == 0;
            int matches;
            if (is_cxx_exception) {
                matches = all || (named_same(names[named[i][j]], names[0]) &&
                                  ((type.properties & 2u) == 0 || (handler->adjectives & 8u) != 0) &&
                                  (thrown.attributes & 7u & ~handler->adjectives) == 0);
            } else {
                matches = all && (handler->adjectives & 0x40u) == 0;
            }
            if (covered && matches) {
                wanted_body = handler->body;
            }
        }
    }
    __CPROVER_assert(cxx_frame_handler(&info, &record, &stack.frame) == CONTINUE_SEARCH, "受けなければ探し続ける");
    __CPROVER_assert(wanted_body == NULL, "合う catch があれば入る");
}
