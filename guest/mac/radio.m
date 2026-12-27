// Which radio buttons turn off when one is clicked or set: by the superview and the action they
// share, and by the order in which they are set and added. Declares what it uses; needs no SDK
// header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (NSInteger)state;
- (void)setState:(NSInteger)state;
- (void)setAllowsMixedState:(BOOL)flag;
- (void)setButtonType:(NSUInteger)type;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (void)performClick:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

int printf(const char *, ...);

enum { COUNT = 10 };
static NSButton *buttons[COUNT];
static const char *const names[COUNT] = {"r1", "r2", "r3", "other-action", "other-view", "other-target", "check", "bare1", "bare2", "push"};

static void show(const char *step) {
    printf("%s:", step);
    for (int at = 0; at < COUNT; at++) {
        printf(" %s=%ld", names[at], [buttons[at] state]);
    }
    printf("\n");
}

@interface Probe : NSObject
- (void)first:(id)sender;
- (void)second:(id)sender;
@end
@implementation Probe
- (void)first:(id)sender {
    show(" in first:");
}
- (void)second:(id)sender {
    show(" in second:");
}
@end

static NSButton *made(NSUInteger type, id target, SEL action) {
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){0, 0, 100, 20}];
    [button setButtonType:type];
    if (target != 0) {
        [button setTarget:target];
    }
    if (action != 0) {
        [button setAction:action];
    }
    return button;
}

static void click(int at) {
    printf("click %s\n", names[at]);
    [buttons[at] performClick:0];
    show(" after");
}

static void set(int at, NSInteger value) {
    printf("set %s %ld\n", names[at], value);
    [buttons[at] setState:value];
    show(" after");
}

// Two radios of one group that are both on (set before they were added), and a mixed one.
static void again(Probe *probe, NSView *aside) {
    NSView *view = [[NSView alloc] initWithFrame:(NSRect){0, 0, 300, 300}];
    for (int at = 0; at < 3; at++) {
        buttons[at] = made(4, probe, @selector(first:));
    }
    [buttons[0] setState:1];
    [buttons[1] setState:1];
    [buttons[2] setAllowsMixedState:1];
    [buttons[2] setState:-1];
    for (int at = 0; at < 3; at++) {
        [view addSubview:buttons[at]];
    }
    show("two on and a mixed one added");
    set(0, 1);
    click(0);
    set(1, 0);
    set(1, 1);
    set(2, -1);
    set(1, 0);
    click(1);
    set(2, -1);
    click(2);
    set(2, -1);
    set(2, 1);
    set(2, -1);
    set(2, 0);
    printf("move r1 aside\n");
    [aside addSubview:buttons[0]];
    show(" after");
    set(0, 1);
    set(1, 1);
    click(0);
}

int main(void) {
    [NSApplication sharedApplication];
    Probe *probe = [[Probe alloc] init];
    Probe *other = [[Probe alloc] init];
    NSView *view = [[NSView alloc] initWithFrame:(NSRect){0, 0, 300, 300}];
    NSView *aside = [[NSView alloc] initWithFrame:(NSRect){0, 0, 300, 300}];
    for (int at = 0; at < 3; at++) {
        buttons[at] = made(4, probe, @selector(first:));
    }
    buttons[3] = made(4, probe, @selector(second:));
    buttons[4] = made(4, probe, @selector(first:));
    buttons[5] = made(4, other, @selector(first:));
    buttons[6] = made(3, probe, @selector(first:));
    buttons[7] = made(4, 0, 0);
    buttons[8] = made(4, 0, 0);
    buttons[9] = made(1, probe, @selector(first:));
    show("made");
    set(0, 1);
    set(1, 1);
    set(0, 1);
    for (int at = 0; at < COUNT; at++) {
        if (at != 4) {
            [view addSubview:buttons[at]];
        }
    }
    [aside addSubview:buttons[4]];
    show("added");
    for (int at = 3; at < 8; at++) {
        set(at, 1);
    }
    set(9, 1);
    click(1);
    click(1);
    click(2);
    set(0, 1);
    set(1, 1);
    set(1, 0);
    set(5, 1);
    click(3);
    click(4);
    click(6);
    click(0);
    click(9);
    set(8, 1);
    click(7);
    set(8, 1);
    [buttons[2] setAllowsMixedState:1];
    set(2, -1);
    click(0);
    set(2, -1);
    set(0, -1);
    [buttons[1] setAction:@selector(second:)];
    show("r2 action changed");
    set(3, 1);
    click(1);
    again(probe, aside);
    return 0;
}
