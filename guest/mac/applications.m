// What a window subclass written in code gets from AppKit: NSApp, super init, the defaults of views
// made with initWithFrame:, the setters such a program calls, a button's action, formatting with
// stringWithFormat: and what closing asks. Declares what it uses; needs no SDK header.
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
@interface NSString : NSObject
+ (instancetype)stringWithFormat:(NSString *)format, ...;
- (const char *)UTF8String;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
- (NSArray *)subviews;
- (void)setAutoresizingMask:(NSUInteger)mask;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
- (BOOL)isEnabled;
@end
@interface NSTextField : NSControl
+ (instancetype)labelWithString:(NSString *)string;
- (void)setBezeled:(BOOL)flag;
- (void)setDrawsBackground:(BOOL)flag;
- (void)setEditable:(BOOL)flag;
- (void)setSelectable:(BOOL)flag;
- (BOOL)isBezeled;
- (BOOL)isEditable;
- (BOOL)isSelectable;
@end
@interface NSButton : NSControl
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
- (NSString *)title;
- (void)setTitle:(NSString *)title;
- (void)setBezelStyle:(NSUInteger)style;
- (void)performClick:(id)sender;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (NSString *)title;
- (void)setTitle:(NSString *)title;
- (void)center;
- (void)setIsVisible:(BOOL)flag;
- (BOOL)isVisible;
- (void)makeMainWindow;
- (BOOL)isMainWindow;
- (void)performClose:(id)sender;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)finishLaunching;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int fflush(void *);

@interface Window : NSWindow {
    NSButton *button;
    NSTextField *label;
    int clicks;
}
- (instancetype)init;
- (void)use;
@end

@implementation Window
- (instancetype)init {
    clicks = 7;
    button = [[NSButton alloc] initWithFrame:(NSRect){50, 225, 90, 25}];
    printf("new button title [%s] value [%s] enabled %d\n", [[button title] UTF8String], [[button stringValue] UTF8String], [button isEnabled]);
    label = [[NSTextField alloc] initWithFrame:(NSRect){50, 80, 200, 20}];
    printf("new field value [%s] bezeled %d editable %d selectable %d\n", [[label stringValue] UTF8String], [label isBezeled], [label isEditable], [label isSelectable]);
    Window *before = self;
    self = [super initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    printf("super init same %d clicks %d visible %d title [%s]\n", self == before, clicks, [self isVisible], [[self title] UTF8String]);
    return self;
}

- (void)use {
    [self setTitle:@"Button example"];
    [button setTitle:@"button1"];
    [button setBezelStyle:1];
    [button setTarget:self];
    [button setAction:@selector(clicked:)];
    [button setAutoresizingMask:12];
    printf("button title [%s] value [%s]\n", [[button title] UTF8String], [[button stringValue] UTF8String]);
    [label setStringValue:@"clicked 0 times"];
    [label setBezeled:0];
    [label setDrawsBackground:0];
    [label setEditable:0];
    printf("label value [%s] bezeled %d editable %d selectable %d\n", [[label stringValue] UTF8String], [label isBezeled], [label isEditable], [label isSelectable]);
    [label setSelectable:0];
    printf("label selectable %d\n", [label isSelectable]);
    [[self contentView] addSubview:button];
    [[self contentView] addSubview:label];
    printf("subviews %lu\n", [[[self contentView] subviews] count]);
    [self center];
    [self setIsVisible:1];
    [self makeMainWindow];
    printf("visible %d main %d\n", [self isVisible], [self isMainWindow]);
    [button performClick:0];
    [button performClick:0];
    printf("label [%s]\n", [[label stringValue] UTF8String]);
    fflush(0);
    [self performClose:0];
    printf("after performClose visible %d\n", [self isVisible]);
    fflush(0);
}

- (void)clicked:(id)sender {
    [label setStringValue:[NSString stringWithFormat:@"clicked %d times", ++clicks]];
    printf("clicked by [%s]\n", [[(NSButton *)sender title] UTF8String]);
}

- (BOOL)windowShouldClose:(id)sender {
    printf("should close, sender is the window %d\n", sender == self);
    return 1;
}
@end

int main(void) {
    printf("NSApp before %d\n", NSApp != 0);
    NSApplication *app = [NSApplication sharedApplication];
    printf("NSApp after %d same %d\n", NSApp != 0, NSApp == app);
    [app finishLaunching];
    Window *window = [[Window alloc] init];
    [window use];
    [NSApp terminate:0];
    printf("terminate returned\n");
    return 0;
}
