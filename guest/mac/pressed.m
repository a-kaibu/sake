// An application that takes its events itself: pressing a button gives the two events of the left
// button, and the action is sent when the second is given to sendEvent: (macOS's record
// mac/objc/golden/appkit-loop.stdout). Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
@class NSString;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSDate : NSObject
+ (NSDate *)distantPast;
+ (NSDate *)distantFuture;
@end
@interface NSEvent : NSObject
- (NSUInteger)type;
@end
@interface NSView : NSObject
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)flag;
@end
extern NSString *const NSDefaultRunLoopMode;
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)finishLaunching;
- (NSEvent *)nextEventMatchingMask:(unsigned long long)mask untilDate:(NSDate *)date inMode:(NSString *)mode dequeue:(BOOL)dequeue;
- (void)sendEvent:(NSEvent *)event;
- (void)updateWindows;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

static int presses;

@interface App : NSObject
@end
@implementation App
- (void)press:(id)sender { say("action %d\n", ++presses); }
- (void)quit:(id)sender { say("quit\n"); [NSApp terminate:sender]; }
@end

int main(void) {
    [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    [window setIsVisible:1];
    App *app = [[App alloc] init];
    [[window contentView] addSubview:[NSButton buttonWithTitle:@"Press" target:app action:@selector(press:)]];
    [[window contentView] addSubview:[NSButton buttonWithTitle:@"Quit" target:app action:@selector(quit:)]];
    [NSApp finishLaunching];
    for (;;) {
        NSEvent *seen = [NSApp nextEventMatchingMask:~0ULL untilDate:[NSDate distantFuture] inMode:NSDefaultRunLoopMode dequeue:0];
        NSEvent *event = [NSApp nextEventMatchingMask:~0ULL untilDate:[NSDate distantFuture] inMode:NSDefaultRunLoopMode dequeue:1];
        say("type %d then %d\n", (int)[seen type], (int)[event type]);
        [NSApp sendEvent:event];
        [NSApp updateWindows];
    }
}
