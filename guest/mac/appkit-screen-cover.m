// The window an application covering the screen makes: borderless on a screen, with a view holding a text
// view, above everything. Prints only what does not depend on geometry. The same source as kikizake's
// mac/objc/appkit-screen-cover.m, whose output on macOS is this program's golden.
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
- (void)release;
- (void)dealloc;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
@end
@interface NSDictionary : NSObject
+ (NSDictionary *)dictionaryWithObject:(id)object forKey:(id)key;
@end
@interface NSAttributedString : NSObject
- (instancetype)initWithString:(NSString *)string attributes:(NSDictionary *)attributes;
@end
@interface NSColor : NSObject
+ (NSColor *)whiteColor;
+ (NSColor *)blackColor;
@end
@interface NSScreen : NSObject
+ (NSScreen *)mainScreen;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
- (void)setBounds:(NSRect)bounds;
@end
@interface NSTextView : NSView
- (NSString *)string;
- (void)insertText:(id)text;
- (void)setDrawsBackground:(BOOL)draws;
- (BOOL)drawsBackground;
- (BOOL)isEditable;
- (BOOL)isSelectable;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer screen:(NSScreen *)screen;
- (NSView *)contentView;
- (void)setContentView:(NSView *)view;
- (void)setLevel:(NSInteger)level;
- (NSInteger)level;
- (BOOL)canBecomeKeyWindow;
- (BOOL)isVisible;
- (void)setBackgroundColor:(NSColor *)color;
- (void)makeKeyAndOrderFront:(id)sender;
- (void)display;
- (void)setFrame:(NSRect)frame display:(BOOL)display animate:(BOOL)animate;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end

extern NSString *const NSForegroundColorAttributeName;
int CGShieldingWindowLevel(void);
int printf(const char *, ...);

@interface Covering : NSWindow
@end
@implementation Covering
- (void)dealloc {
    printf("window dealloc\n");
    [super dealloc];
}
@end

static void window(const char *name, NSWindow *w) {
    printf("%s level %ld visible %d can %d\n", name, [w level], [w isVisible], [w canBecomeKeyWindow]);
}

static void text(const char *name, NSTextView *view) {
    printf("%s [%s] editable %d selectable %d draws %d\n", name, [[view string] UTF8String], [view isEditable],
           [view isSelectable], [view drawsBackground]);
}

int main(void) {
    [NSApplication sharedApplication];
    NSRect zero = {0, 0, 0, 0};
    NSWindow *w = [[Covering alloc] initWithContentRect:zero styleMask:0 backing:2 defer:0 screen:[NSScreen mainScreen]];
    window("made", w);
    NSWindow *titled = [[NSWindow alloc] initWithContentRect:zero styleMask:1 backing:2 defer:1 screen:0];
    window("titled", titled);
    NSDictionary *white = [NSDictionary dictionaryWithObject:[NSColor whiteColor] forKey:NSForegroundColorAttributeName];
    NSAttributedString *letter = [[NSAttributedString alloc] initWithString:@"H" attributes:white];
    NSTextView *view = [[NSTextView alloc] initWithFrame:zero];
    text("text made", view);
    [view insertText:letter];
    [view setDrawsBackground:0];
    text("text inserted", view);
    [view insertText:@"i"];
    text("text appended", view);
    NSView *content = [[NSView alloc] initWithFrame:zero];
    [content addSubview:view];
    [w setContentView:content];
    printf("content %d\n", [w contentView] == content);
    [content setBounds:zero];
    [w setLevel:CGShieldingWindowLevel()];
    window("raised", w);
    [w setBackgroundColor:[NSColor blackColor]];
    [w makeKeyAndOrderFront:0];
    [w display];
    [w setFrame:zero display:1 animate:1];
    window("ordered", w);
    printf("releasing\n");
    [w release];
    printf("released\n");
    return 0;
}
