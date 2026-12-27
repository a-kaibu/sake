// kikizake の mac/objc/appkit-mainmenu.m から NSLog の行を受ける所を除いた写し (NSLog は log.m)。期待する出力は
// golden/appkit-mainmenu.stdout の `logged` でない行。
// The pieces the MainMenu example of a Cocoa sample uses: the line NSLog writes, localized strings without
// bundle resources, menu item subscripts, and which items menu validation enables.
// Declares what it uses; needs no SDK header.
typedef struct {
    double x, y;
} NSPoint;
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
- (NSString *)description;
- (NSString *)className;
- (NSString *)accessibilityRole;
- (NSString *)accessibilitySubrole;
- (NSString *)accessibilityTitle;
- (id)accessibilityValue;
- (NSString *)accessibilityLabel;
- (id)accessibilityChildren;
- (BOOL)accessibilityPerformPress;
- (BOOL)respondsToSelector:(SEL)selector;
- (id)accessibilityAttributeValue:(NSString *)attribute;
- (void)accessibilityPerformAction:(NSString *)action;
- (NSString *)accessibilityRoleDescription;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
+ (instancetype)stringWithUTF8String:(const char *)bytes;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
- (NSArray *)subviews;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (void)setIsVisible:(BOOL)visible;
- (void)makeMainWindow;
- (BOOL)isKeyWindow;
- (BOOL)isMainWindow;
@end
int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))
static const char *text(id value) {
    return value == 0 ? "nil" : [[value description] UTF8String];
}
@interface NSMenu : NSObject
- (instancetype)initWithTitle:(NSString *)title;
- (NSString *)title;
- (void)addItem:(id)item;
- (NSArray *)itemArray;
- (NSInteger)numberOfItems;
- (BOOL)autoenablesItems;
- (void)update;
- (void)performActionForItemAtIndex:(NSInteger)index;
@end
@interface NSMenuItem : NSObject
- (instancetype)initWithTitle:(NSString *)title action:(SEL)action keyEquivalent:(NSString *)key;
+ (NSMenuItem *)separatorItem;
- (NSString *)title;
- (NSString *)keyEquivalent;
- (void)setKeyEquivalentModifierMask:(NSUInteger)mask;
- (void)setTarget:(id)target;
- (id)target;
- (NSUInteger)keyEquivalentModifierMask;
- (void)setSubmenu:(NSMenu *)menu;
- (NSMenu *)submenu;
- (BOOL)isEnabled;
- (BOOL)isSeparatorItem;
- (BOOL)isHidden;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)setMainMenu:(NSMenu *)menu;
- (NSMenu *)mainMenu;
- (void)setWindowsMenu:(NSMenu *)menu;
- (void)setHelpMenu:(NSMenu *)menu;
- (void)setServicesMenu:(NSMenu *)menu;
- (id)targetForAction:(SEL)action;
- (BOOL)setActivationPolicy:(NSInteger)policy;
- (void)activateIgnoringOtherApps:(BOOL)flag;
- (void)finishLaunching;
@end
@interface NSProcessInfo : NSObject
+ (NSProcessInfo *)processInfo;
- (NSString *)processName;
@end
void NSLog(NSString *format, ...);
@interface NSDate : NSObject
+ (NSDate *)dateWithTimeIntervalSinceNow:(double)seconds;
@end
@interface NSRunLoop : NSObject
+ (NSRunLoop *)currentRunLoop;
- (void)runUntilDate:(NSDate *)date;
@end
@interface NSWindow (Order)
- (void)makeKeyAndOrderFront:(id)sender;
@end
@interface NSArray (Subscript)
- (id)objectAtIndexedSubscript:(NSUInteger)index;
@end
@interface NSBundle : NSObject
+ (NSBundle *)mainBundle;
- (NSString *)localizedStringForKey:(NSString *)key value:(NSString *)value table:(NSString *)table;
@end
@interface Window : NSWindow
@end
@implementation Window
- (void)fileNew:(id)sender {
    say("fileNew from [%s]\n", [[sender title] UTF8String]);
}
@end

static NSMenuItem *add(NSMenu *menu, NSString *title, SEL action, NSString *key) {
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:action keyEquivalent:key];
    [menu addItem:item];
    return item;
}

static void list(NSMenu *menu) {
    NSArray *items = [menu itemArray];
    for (NSUInteger at = 0; at < [items count]; at++) {
        NSMenuItem *item = items[at];
        say("  [%s] mask %lx enabled %d submenu %d target %d\n", [[item title] UTF8String], [item keyEquivalentModifierMask],
            [item isEnabled], [item submenu] != 0, [item target] != 0);
    }
}

int main(void) {
    NSApplication *app = [NSApplication sharedApplication];
    NSBundle *bundle = [NSBundle mainBundle];
    say("bundle %d\n", bundle != 0);
    say("localized [%s]\n", [[bundle localizedStringForKey:@"About %@" value:@"" table:0] UTF8String]);
    say("localized value nil [%s]\n", [[bundle localizedStringForKey:@"New" value:0 table:0] UTF8String]);
    say("localized value [%s]\n", [[bundle localizedStringForKey:@"New" value:@"Other" table:0] UTF8String]);
    NSMenu *bar = [[NSMenu alloc] init];
    [app setMainMenu:bar];
    NSMenuItem *holder = [[NSMenuItem alloc] init];
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"First"];
    [bar addItem:holder];
    [holder setSubmenu:menu];
    say("holder title [%s] count %ld subscript %d\n", [[holder title] UTF8String], [bar numberOfItems], [bar itemArray][0] == holder);
    Window *window = [[Window alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    [window setIsVisible:1];
    [window makeMainWindow];
    add(menu, @"About", @selector(orderFrontStandardAboutPanel:), @"");
    add(menu, @"Hide", @selector(hide:), @"h");
    add(menu, @"Hide Other", @selector(hideOtherApplications:), @"h");
    add(menu, @"Show All", @selector(unhideAllApplications:), @"");
    add(menu, @"Quit", @selector(terminate:), @"q");
    NSMenuItem *services = add(menu, @"Services", 0, @"");
    [services setSubmenu:[[NSMenu alloc] init]];
    add(menu, @"Nobody", @selector(nobodyAnswers:), @"");
    NSMenuItem *targeted = add(menu, @"Targeted", @selector(fileNew:), @"");
    [targeted setTarget:window];
    NSMenuItem *wrong = add(menu, @"Wrong target", @selector(nobodyAnswers:), @"");
    [wrong setTarget:window];
    [add(menu, @"Masked", 0, @"m") setKeyEquivalentModifierMask:0x180000];
    say("before update\n");
    list(menu);
    [menu update];
    say("after update\n");
    list(menu);
    say("perform targeted\n");
    [menu performActionForItemAtIndex:7];
    say("perform wrong\n");
    [menu performActionForItemAtIndex:8];
    say("end\n");
    return 0;
}
