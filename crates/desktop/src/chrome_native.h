#ifndef LINXTERM_CHROME_NATIVE_H
#define LINXTERM_CHROME_NATIVE_H
#include "agent_notes.h"
#include "window_tools.h"
#include "native_glass.h"
#include <QBuffer>
#include <QDir>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QTimer>
#include <QVector>
#include <QtMath>
// The installed Chrome's windows inside LinXTerm's tabs on Windows, and the installed Firefox's
// in the same way: "Chrome" below means either, where nothing else is said. Each tab has a
// window of LinXTerm's own that holds Chrome's: it is moved, hidden and cut to shape as a tab needs,
// while Chrome's window fills it. On Linux Chrome is drawn through an X server; see chrome_bridge.rs.

// The agent's pointer, grid and numbers on a picture that Chrome made. May be called from any thread.
inline QString chrome_notes(const QString& png,const QString& notes) {
    QImage image;
    if(!image.loadFromData(QByteArray::fromBase64(png.toLatin1()),"PNG"))return {};
    agent_notes_draw(image,QJsonDocument::fromJson(notes.toUtf8()).object());
    QByteArray made;QBuffer buffer(&made);buffer.open(QIODevice::WriteOnly);
    if(!image.save(&buffer,"PNG"))return {};
    return QString::fromUtf8(QJsonDocument(QJsonObject{{"image_data",QString::fromLatin1(made.toBase64())},{"image_width",image.width()},{"image_height",image.height()}}).toJson(QJsonDocument::Compact));
}
#ifdef Q_OS_WIN
namespace linxterm_chrome {
struct Place {
    HWND host=nullptr,chrome=nullptr;
    // The page itself went full screen: Chrome then draws no frame.
    bool fullscreen=false,overlaid=false;
    QRect given;
    QVector<NativeHole> holes;int own=0; // How many of them are for the browser's own buttons.
};
inline QHash<QString,Place>& places(){static QHash<QString,Place> all;return all;}
// Chrome's window is inside the holder's without being a child window of it. Windows never counts a
// child window as the active one, and Chrome's own address bar takes keys only while its window is. While something of
// LinXTerm's is over it, it is a child window after all, so that a click on it reaches LinXTerm.
inline void wear(HWND chrome,bool child) {
    const auto style=DWORD(GetWindowLongPtrW(chrome,GWL_STYLE)),wanted=(style&~DWORD(WS_CHILD|WS_POPUP))|DWORD(child?WS_CHILD:WS_POPUP);
    if(style!=wanted)SetWindowLongPtrW(chrome,GWL_STYLE,LONG_PTR(wanted));
}
// IsChild() looks only at child windows.
inline bool within(HWND outer,HWND window) {
    for(;outer && window;window=GetAncestor(window,GA_PARENT))if(window==outer)return true;
    return false;
}
inline bool hasKeys(HWND host){return within(host,GetForegroundWindow()) || within(host,GetFocus());}
// The keyboard back from Chrome to the window around it.
inline void takeBack(HWND top) {
    if(GetForegroundWindow()!=top && front_window()==top)SetForegroundWindow(top);
    SetFocus(top);
}
inline LRESULT CALLBACK holderProc(HWND window,UINT message,WPARAM a,LPARAM b) {
    if(message==WM_ERASEBKGND){RECT all;GetClientRect(window,&all);FillRect(reinterpret_cast<HDC>(a),&all,static_cast<HBRUSH>(GetStockObject(DKGRAY_BRUSH)));return 1;}
    return DefWindowProcW(window,message,a,b);
}
inline HWND holder(HWND parent) {
    static const ATOM kind=[]{
        WNDCLASSW made{};made.lpfnWndProc=holderProc;made.hInstance=GetModuleHandleW(nullptr);made.lpszClassName=L"LinXTermChromeHolder";
        made.hCursor=LoadCursorW(nullptr,reinterpret_cast<LPCWSTR>(IDC_ARROW));return RegisterClassW(&made);
    }();
    return kind?CreateWindowExW(0,reinterpret_cast<LPCWSTR>(ULONG_PTR(kind)),L"",WS_CHILD|WS_CLIPCHILDREN|WS_CLIPSIBLINGS,0,0,800,600,parent,nullptr,GetModuleHandleW(nullptr),nullptr):nullptr;
}
// A whole browser window of Chrome's or Firefox's, by its kind.
inline bool browserKind(HWND window) {
    wchar_t kind[64]{};GetClassNameW(window,kind,64);
    return wcscmp(kind,L"Chrome_WidgetWin_1")==0 || wcscmp(kind,L"MozillaWindowClass")==0;
}
inline HWND handle(const QJsonValue& value){return reinterpret_cast<HWND>(quintptr(value.toString().toULongLong()));}
inline QString text(HWND window){wchar_t words[512];const int size=GetWindowTextW(window,words,512);return QString::fromWCharArray(words,size);}
// Chrome can bring its window to the front by itself when an agent loads a page, and LinXTerm's comes with it.
// Windows does not always refuse it, and nothing asked of Chrome's window prevents it. The
// window that was in front then gets its place back.
// `was` is empty while LinXTerm is the one in front; `chromes` are the processes whose windows it holds or waits for.
struct Front{HWND was=nullptr;bool returning=false;QSet<DWORD> chromes;};
inline Front& front(){static Front one;return one;}
inline bool ours(HWND window){DWORD owner=0;GetWindowThreadProcessId(GetAncestor(window,GA_ROOT),&owner);return owner==GetCurrentProcessId();}
// A window of a Chrome that LinXTerm holds or waits for, or a question of its own over LinXTerm's window, which
// another program of Chrome's shows.
inline bool chromes(HWND window) {
    DWORD owner=0;GetWindowThreadProcessId(window,&owner);
    if(front().chromes.contains(owner))return true;
    const HWND below=GetWindow(window,GW_OWNER);
    return below && !ours(window) && ours(below);
}
// Whether a person may have meant LinXTerm: a click where it is, or a button, Alt or the Windows key held.
inline bool asked() {
    LASTINPUTINFO last{};last.cbSize=sizeof(last);
    if(!GetLastInputInfo(&last) || GetTickCount()-last.dwTime>=700)return false;
    for(const int key:{VK_LBUTTON,VK_RBUTTON,VK_MBUTTON,VK_MENU,VK_LWIN,VK_RWIN})if(GetAsyncKeyState(key)<0)return true;
    POINT at{};const HWND under=GetCursorPos(&at)?WindowFromPoint(at):nullptr;
    return under && ours(under);
}
inline void giveBack(int tries) {
    auto& f=front();
    if(tries<=0 || !IsWindow(f.was) || !IsWindowVisible(f.was) || IsIconic(f.was)){f.returning=false;return;}
    const HWND now=GetForegroundWindow();
    if(now && (ours(now) || chromes(now)))SetForegroundWindow(f.was);
    // Chrome's window comes first and LinXTerm's a moment later, so it is looked at again.
    QTimer::singleShot(20,qGuiApp,[tries]{giveBack(tries-1);});
}
// The window around a Chrome that has the keyboard is not the active one to Windows, which would draw its title bar
// as that of a window behind. `raise`: a click on Chrome does not bring the window around it up by itself either.
inline void dress(bool raise) {
    static HWND dressed=nullptr;
    const HWND now=GetForegroundWindow(),top=GetAncestor(now,GA_ROOT);
    const bool held=now!=top && ours(top);
    if(dressed && dressed!=top && IsWindow(dressed))DefWindowProcW(dressed,WM_NCACTIVATE,FALSE,0);
    dressed=held?top:nullptr;
    if(!held)return;
    DefWindowProcW(top,WM_NCACTIVATE,TRUE,0);
    if(raise)SetWindowPos(top,HWND_TOP,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
}
inline void CALLBACK cameForward(HWINEVENTHOOK,DWORD,HWND window,LONG object,LONG,DWORD,DWORD) {
    auto& f=front();
    if(object!=OBJID_WINDOW || !window)return;
    // Only Chrome's own window does this: a person's Alt+Tab or the taskbar brings LinXTerm's.
    const bool its=chromes(window);
    dress(!f.returning && its && (!f.was || asked()));
    if(f.returning)return;
    if(!its && !ours(window)){f.was=window;return;}
    if(!its || asked()){f.was=nullptr;return;}
    if(!f.was)return;
    f.returning=true;giveBack(10);
}
inline void watchFront() {
    static const HWINEVENTHOOK hook=[]{
        const HWND now=GetForegroundWindow();if(now && !ours(now))front().was=now;
        return SetWinEventHook(EVENT_SYSTEM_FOREGROUND,EVENT_SYSTEM_FOREGROUND,nullptr,cameForward,0,0,WINEVENT_OUTOFCONTEXT);
    }();
    Q_UNUSED(hook);
}
// Chrome's whole browser windows standing by themselves: not its menus, questions or tooltips.
inline QJsonArray windows(DWORD process) {
    struct Asked{DWORD process;QJsonArray found;} asked{process,{}};
    EnumWindows([](HWND window,LPARAM data)->BOOL{
        auto& asked=*reinterpret_cast<Asked*>(data);
        DWORD owner=0;GetWindowThreadProcessId(window,&owner);
        const auto style=GetWindowLongPtrW(window,GWL_STYLE);
        if(owner!=asked.process || !IsWindowVisible(window) || GetWindow(window,GW_OWNER) || !browserKind(window) || (style&WS_CAPTION)!=WS_CAPTION)return TRUE;
        RECT place{};GetWindowRect(window,&place);
        asked.found.append(QJsonObject{{"window",QString::number(quintptr(window))},{"title",text(window)},{"x",int(place.left)},{"y",int(place.top)}});
        return TRUE;
    },reinterpret_cast<LPARAM>(&asked));
    return asked.found;
}
// Chrome opens each window by itself first, and only then can it be held in a tab. While one is
// expected, its windows are moved above the screens as they appear, and keep their place from left to right, by
// which they are told apart. One that no tab took comes back on the screen.
constexpr int Above=-20000;
inline bool standsAlone(HWND window) {
    return browserKind(window) && (GetWindowLongPtrW(window,GWL_STYLE)&WS_CAPTION)==WS_CAPTION &&
        !GetWindow(window,GW_OWNER) && GetAncestor(window,GA_PARENT)==GetDesktopWindow();
}
inline void moveUpDown(HWND window,bool up) {
    RECT at{};
    if(!GetWindowRect(window,&at) || (qAbs(at.top)>-Above/2)==up)return;
    SetWindowPos(window,nullptr,at.left,up?Above:80,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);
}
inline void CALLBACK appeared(HWINEVENTHOOK,DWORD,HWND window,LONG object,LONG,DWORD,DWORD) {
    if(object!=OBJID_WINDOW || !window || !standsAlone(window))return;
    // Chrome may place its window again itself, but not for ever.
    static QHash<HWND,int> moved;
    if(moved.size()>256)moved.clear();
    if(moved[window]++<40)moveUpDown(window,true);
}
// Told of by Windows in a thread of its own, so that a busy LinXTerm does not let a window show meanwhile.
inline void expect(DWORD process,bool on) {
    static const DWORD thread=[]{
        DWORD id=0;const HANDLE ready=CreateEventW(nullptr,TRUE,FALSE,nullptr);
        const HANDLE made=CreateThread(nullptr,0,[](void* ready)->DWORD{
            MSG message;PeekMessageW(&message,nullptr,WM_USER,WM_USER,PM_NOREMOVE);SetEvent(ready);
            QHash<DWORD,QVector<HWINEVENTHOOK>> hooks;
            while(GetMessageW(&message,nullptr,0,0)>0) {
                if(message.hwnd || message.message!=WM_APP){DispatchMessageW(&message);continue;}
                const auto process=DWORD(message.wParam);
                for(const auto hook:hooks.take(process))UnhookWinEvent(hook);
                if(message.lParam)for(const DWORD from:{DWORD(EVENT_OBJECT_CREATE),DWORD(EVENT_OBJECT_LOCATIONCHANGE)})
                    if(const auto hook=SetWinEventHook(from,from==EVENT_OBJECT_CREATE?DWORD(EVENT_OBJECT_SHOW):from,nullptr,appeared,process,0,WINEVENT_OUTOFCONTEXT))hooks[process].append(hook);
                // Those there already: out of sight now, or back.
                struct Asked{DWORD process;bool up;} asked{process,message.lParam!=0};
                EnumWindows([](HWND window,LPARAM data)->BOOL{
                    const auto& asked=*reinterpret_cast<Asked*>(data);
                    DWORD owner=0;GetWindowThreadProcessId(window,&owner);
                    if(owner==asked.process && !asked.up && standsAlone(window))moveUpDown(window,false);
                    return TRUE;
                },reinterpret_cast<LPARAM>(&asked));
            }
            return 0;
        },ready,0,&id);
        if(made){WaitForSingleObject(ready,2000);CloseHandle(made);}
        CloseHandle(ready);
        return made?id:0;
    }();
    if(thread)PostThreadMessageW(thread,WM_APP,process,on?1:0);
}
// Chrome asks where to save a download when the person's Google account says so, whatever LinXTerm set in the
// profile. LinXTerm asks that itself, so Chrome's question is answered as it stands when it
// offers the folder LinXTerm waits at. Says whether one is left for the person.
inline QJsonObject answerSave(const QString& held) {
    struct Asked{QString held;bool left=false;} asked{QDir::toNativeSeparators(held),false};
    EnumWindows([](HWND window,LPARAM data)->BOOL{
        auto& asked=*reinterpret_cast<Asked*>(data);
        wchar_t kind[32]{};GetClassNameW(window,kind,32);
        const HWND owner=GetWindow(window,GW_OWNER);
        if(wcscmp(kind,L"#32770")!=0 || !IsWindowVisible(window) || !owner || !ours(owner))return TRUE;
        // The parts of a Save window, the same in every language: the name (1001, where opening a file has
        // 1148), the button that accepts, and the folder at the end of the address.
        struct Parts{bool name=false,accept=false;QString folder;} parts;
        EnumChildWindows(window,[](HWND part,LPARAM data)->BOOL{
            auto& parts=*reinterpret_cast<Parts*>(data);
            wchar_t kind[32]{};GetClassNameW(part,kind,32);
            const int number=GetDlgCtrlID(part);
            if(number==1001) {
                wchar_t words[1024]{};DWORD_PTR size=0;
                if(!SendMessageTimeoutW(part,WM_GETTEXT,1024,reinterpret_cast<LPARAM>(words),SMTO_ABORTIFHUNG,200,&size))return TRUE;
                const auto said=QString::fromWCharArray(words);
                if(wcscmp(kind,L"Edit")==0)parts.name=!said.isEmpty();
                else if(wcscmp(kind,L"ToolbarWindow32")==0)parts.folder=said;
            }
            else if(number==IDOK && wcscmp(kind,L"Button")==0)parts.accept=IsWindowEnabled(part);
            return TRUE;
        },reinterpret_cast<LPARAM>(&parts));
        if(!parts.name || !parts.accept)return TRUE;
        static QHash<HWND,QElapsedTimer> answered;
        if(parts.folder.endsWith(QLatin1Char(' ')+asked.held,Qt::CaseInsensitive) && !answered.contains(window)) {
            if(answered.size()>64)answered.clear();
            answered[window].start();
            PostMessageW(window,WM_COMMAND,IDOK,0);
        }
        else if(!answered.contains(window) || answered[window].elapsed()>3000)asked.left=true;
        return TRUE;
    },reinterpret_cast<LPARAM>(&asked));
    return {{"ok",true},{"left",asked.left}};
}
// Stands by itself again, unseen: Chrome closes a window properly only then.
inline void letGo(Place& place) {
    if(place.chrome && IsWindow(place.chrome)) {
        if(hasKeys(place.host))takeBack(GetAncestor(place.host,GA_ROOT));
        ShowWindow(place.chrome,SW_HIDE);
        // Firefox shows its window once more as it is closed, so by itself it is above the screens.
        SetWindowPos(place.chrome,nullptr,0,Above,0,0,SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);
        SetParent(place.chrome,nullptr);
        SetWindowLongPtrW(place.chrome,GWL_STYLE,(GetWindowLongPtrW(place.chrome,GWL_STYLE)&~LONG_PTR(WS_CHILD|WS_POPUP))|WS_OVERLAPPEDWINDOW);
    }
    place.chrome=nullptr;
}
inline void drop(const QString& tab) {
    linxterm_glass::pictures().remove(tab);
    auto place=places().take(tab);
    letGo(place);
    if(place.host)DestroyWindow(place.host);
}
inline QJsonObject show(const QJsonObject& a) {
    const auto tab=a.value("tab").toString();
    auto* window=linxterm_window_named(a.value("in").toString());
    const HWND chrome=handle(a.value("window"));
    if(!window || !IsWindow(chrome))return {{"ok",true},{"gone",true}};
    const HWND top=reinterpret_cast<HWND>(window->winId());
    const qreal scale=window->devicePixelRatio();
    watchFront();
    auto& place=places()[tab];
    if(!place.host && !(place.host=holder(top)))return {{"ok",false},{"error","The tab could not be made ready for Chrome."}};
    if(GetParent(place.host)!=top){ShowWindow(place.host,SW_HIDE);SetParent(place.host,top);}
    if(place.chrome!=chrome) {
        letGo(place);
        if(IsIconic(chrome) || IsZoomed(chrome))ShowWindow(chrome,SW_SHOWNOACTIVATE);
        const auto style=GetWindowLongPtrW(chrome,GWL_STYLE)&~LONG_PTR(WS_CAPTION|WS_THICKFRAME|WS_POPUP|WS_SYSMENU|WS_MINIMIZEBOX|WS_MAXIMIZEBOX|WS_MAXIMIZE|WS_MINIMIZE);
        SetWindowLongPtrW(chrome,GWL_STYLE,style|WS_CHILD);
        SetParent(chrome,place.host);
        // It may have been the window in front by itself.
        if(GetActiveWindow()==chrome || GetForegroundWindow()==chrome)SetActiveWindow(top);
        wear(chrome,!IsWindowEnabled(place.host));
        place.chrome=chrome;place.fullscreen=false;place.given=QRect();
    }
    const QRect area(qRound(a.value("x").toDouble()*scale),qRound(a.value("y").toDouble()*scale),qRound(a.value("width").toDouble()*scale),qRound(a.value("height").toDouble()*scale));
    const bool shown=a.value("visible").toBool() && area.width()>0 && area.height()>0;
    // Its own minimize and maximize have no meaning in a tab.
    if(IsIconic(chrome) || IsZoomed(chrome)){ShowWindow(chrome,SW_SHOWNOACTIVATE);place.given=QRect();}
    if(shown) {
        SetWindowPos(place.host,nullptr,area.x(),area.y(),area.width(),area.height(),SWP_NOACTIVATE|SWP_NOZORDER);
        RECT now{};GetWindowRect(chrome,&now);MapWindowPoints(nullptr,place.host,reinterpret_cast<POINT*>(&now),2);
        const QRect is(now.left,now.top,now.right-now.left,now.bottom-now.top);
        // A page that goes full screen makes Chrome's window as large as the screen. It stays in its tab.
        if(!place.given.isNull() && is!=place.given) {
            MONITORINFO screen{};screen.cbSize=sizeof(screen);GetMonitorInfoW(MonitorFromWindow(top,MONITOR_DEFAULTTONEAREST),&screen);
            place.fullscreen=is.width()==screen.rcMonitor.right-screen.rcMonitor.left && is.height()==screen.rcMonitor.bottom-screen.rcMonitor.top;
        }
        // Chrome keeps room for the frame it would have by itself, which is left outside the tab.
        // Firefox says how much, as the space around the part of its window that it draws in.
        POINT drawn{0,0};RECT whole{};ClientToScreen(chrome,&drawn);GetWindowRect(chrome,&whole);
        const int own=int(drawn.x-whole.left);
        const int frame=place.fullscreen?0:own>0?own:qRound(7*scale);
        const QRect wanted(-frame,0,area.width()+2*frame,area.height()+frame);
        if(is!=wanted)SetWindowPos(chrome,nullptr,wanted.x(),wanted.y(),wanted.width(),wanted.height(),SWP_NOACTIVATE|SWP_NOZORDER|(place.given.isNull()?SWP_FRAMECHANGED:0));
        place.given=wanted;
    }
    // LinXTerm draws underneath, so what it opens over the page shows through holes, as over RDP.
    QVector<NativeHole> holes;
    if(shown)for(const auto& entry:a.value("holes").toArray())holes.append(native_hole(entry.toObject(),scale,area.x(),area.y()));
    // The browser's own minimize, maximize and close buttons, beside its tabs: the tab has its own.
    wchar_t kind[32]{};GetClassNameW(chrome,kind,32);
    const int buttons=qRound((wcscmp(kind,L"MozillaWindowClass")==0?44:40)*scale);
    const int own=shown && !place.fullscreen?1:0;
    if(own)holes.append({QRect(area.width()-qRound(138*scale),0,qRound(138*scale),buttons),0});
    const auto glass=linxterm_glass::behind(tab,place.host,place.holes,place.own,holes,shown && a.value("glass").toBool(),shown && native_clear(a),[]{return QImage();});
    if(holes!=place.holes && !glass.hold) {
        place.holes=holes;place.own=own;
        native_cut(place.host,holes);
    }
    place.overlaid=a.value("overlaid").toBool();
    if((place.overlaid || !shown) && hasKeys(place.host))takeBack(top);
    wear(chrome,place.overlaid);
    if(bool(IsWindowEnabled(place.host))==place.overlaid)EnableWindow(place.host,!place.overlaid);
    ShowWindow(place.host,shown?SW_SHOWNA:SW_HIDE);
    if(shown)ShowWindow(chrome,SW_SHOWNA);
    // A new window can keep the keyboard as it is put in the tab, while the window around it is the active one. Once it
    // is the active one itself, Windows would not tell it again of a keyboard it has, and Firefox then takes its page to
    // be without: clicks came, but no typing. So it is taken back first.
    if(shown && !place.overlaid && GetForegroundWindow()==top && within(place.host,GetFocus()))SetFocus(top);
    if(shown && !place.overlaid && a.value("focus").toBool() && front_window()==top)SetForegroundWindow(chrome);
    return {{"ok",true},{"title",text(chrome)},{"fullscreen",place.fullscreen},{"focus",hasKeys(place.host)},{"picture",glass.picture},{"again",glass.again}};
}
}
#endif
inline QString chrome_native_action(const QString& command,const QString& payload) {
    const auto a=QJsonDocument::fromJson(payload.toUtf8()).object();
    QJsonObject result{{"ok",true}};
#ifdef Q_OS_WIN
    using namespace linxterm_chrome;
    const auto tab=a.value("tab").toString();
    if(command==QStringLiteral("windows")) {
        const auto process=DWORD(a.value("process").toDouble());
        front().chromes.insert(process);watchFront();
        result["windows"]=windows(process);
    }
    else if(command==QStringLiteral("show"))result=show(a);
    else if(command==QStringLiteral("expect"))expect(DWORD(a.value("process").toDouble()),a.value("on").toBool());
    else if(command==QStringLiteral("answer_save"))result=answerSave(a.value("held").toString());
    else if(command==QStringLiteral("title"))result["title"]=text(handle(a.value("window")));
    else if(command==QStringLiteral("let_go")) {
        if(places().contains(tab)) {
            const HWND chrome=places()[tab].chrome;
            letGo(places()[tab]);ShowWindow(places()[tab].host,SW_HIDE);
            // Each at a place of its own, where it comes back, so that it can be told from the others. Small, and
            // below the screens: Chrome opens it again as near to there as it is wholly seen, until it is moved.
            if(chrome && a.contains("at"))SetWindowPos(chrome,nullptr,80+60*a.value("at").toInt(),-Above,160,80,SWP_NOACTIVATE|SWP_NOZORDER);
        }
    }
    else if(command==QStringLiteral("drop"))drop(tab);
    // Out of a window that may close, which would end Chrome's inside it: kept unseen in the main one.
    else if(command==QStringLiteral("park")) {
        auto* window=linxterm_window();const auto place=places().constFind(tab);
        if(window && place!=places().constEnd() && place->host){ShowWindow(place->host,SW_HIDE);SetParent(place->host,reinterpret_cast<HWND>(window->winId()));}
    }
    // Chrome's own command to end with every window, so that all of them come back together.
    else if(command==QStringLiteral("end"))PostMessageW(handle(a.value("window")),WM_COMMAND,34031,0);
    else if(command==QStringLiteral("close"))PostMessageW(handle(a.value("window")),WM_CLOSE,0,0);
    else result["ok"]=false;
#else
    Q_UNUSED(command);Q_UNUSED(a);result["ok"]=false;
#endif
    return QString::fromUtf8(QJsonDocument(result).toJson(QJsonDocument::Compact));
}
#endif
