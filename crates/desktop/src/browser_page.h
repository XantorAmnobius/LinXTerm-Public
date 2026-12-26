#ifndef LINXTERM_BROWSER_PAGE_H
#define LINXTERM_BROWSER_PAGE_H
#include "agent_notes.h"
#include "window_tools.h"
#include <QBuffer>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPointer>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTimer>
#include <QString>
#include <QWheelEvent>

// Screenshots of the page in a browser tab, and input into it, for an agent a person has allowed.
// Events go straight to the page's own item, so the real mouse pointer and the window in front are
// left alone. Nothing here links against the engine, which is optional.
inline QQuickWindow* browser_page_window(const QString& name) {
    if(!name.startsWith(QStringLiteral("LinXTerm")))return nullptr;
    for(auto* window:QGuiApplication::topLevelWindows())
        if(window->objectName()==name)return qobject_cast<QQuickWindow*>(window);
    return nullptr;
}
inline QQuickItem* browser_page_view(QQuickItem* item) {
    if(!item || !item->isVisible())return nullptr;
    if(item->objectName()==QStringLiteral("BrowserEngine"))return item;
    for(auto* child:item->childItems())if(auto* found=browser_page_view(child))return found;
    return nullptr;
}
inline QQuickItem* browser_page_surface(QQuickItem* view) {
    for(auto* child:view->childItems())
        if(QByteArray(child->metaObject()->className()).contains("RenderWidgetHostViewQtDelegate"))return child;
    return nullptr;
}
inline void browser_page_mouse(QQuickWindow* window,QQuickItem* surface,QEvent::Type type,QPointF at,Qt::MouseButton button,Qt::MouseButtons held,quint64 time) {
    const auto scene=surface->mapToScene(at);
    QMouseEvent event(type,at,scene,window->mapToGlobal(scene),button,held,Qt::NoModifier);
    event.setTimestamp(time);
    QCoreApplication::sendEvent(surface,&event);
}
inline void browser_page_key(QQuickItem* surface,int key,Qt::KeyboardModifiers modifiers,const QString& text,quint64 time) {
    QKeyEvent press(QEvent::KeyPress,key,modifiers,text);
    press.setTimestamp(time);
    QCoreApplication::sendEvent(surface,&press);
    QKeyEvent release(QEvent::KeyRelease,key,modifiers,text);
    release.setTimestamp(time+1);
    QCoreApplication::sendEvent(surface,&release);
}
// The names here are the ones crates/core/src/browser.rs allows.
inline bool browser_page_named_key(QQuickItem* surface,const QString& name,quint64 time) {
    struct Named {const char* name;int key;Qt::KeyboardModifiers modifiers;const char* text;};
    static const Named keys[]={
        {"Return",Qt::Key_Return,Qt::NoModifier,"\r"},{"Tab",Qt::Key_Tab,Qt::NoModifier,"\t"},
        {"Shift+Tab",Qt::Key_Backtab,Qt::ShiftModifier,""},{"Escape",Qt::Key_Escape,Qt::NoModifier,"\x1b"},
        {"Backspace",Qt::Key_Backspace,Qt::NoModifier,"\b"},{"Delete",Qt::Key_Delete,Qt::NoModifier,"\x7f"},
        {"Up",Qt::Key_Up,Qt::NoModifier,""},{"Down",Qt::Key_Down,Qt::NoModifier,""},
        {"Left",Qt::Key_Left,Qt::NoModifier,""},{"Right",Qt::Key_Right,Qt::NoModifier,""},
        {"Home",Qt::Key_Home,Qt::NoModifier,""},{"End",Qt::Key_End,Qt::NoModifier,""},
        {"PageUp",Qt::Key_PageUp,Qt::NoModifier,""},{"PageDown",Qt::Key_PageDown,Qt::NoModifier,""},
        {"Space",Qt::Key_Space,Qt::NoModifier," "},{"Ctrl+A",Qt::Key_A,Qt::ControlModifier,"\x01"},
    };
    for(const auto& named:keys)if(name==QLatin1String(named.name)){
        browser_page_key(surface,named.key,named.modifiers,QString::fromLatin1(named.text),time);
        return true;
    }
    return false;
}
inline void browser_page_text(QQuickItem* surface,const QString& text,quint64 time) {
    for(const auto point:text.toUcs4()) {
        // Below Latin-1 a character's number is also its Qt key.
        const int key=point<0x100?QChar(point).toUpper().unicode():int(Qt::Key_unknown);
        browser_page_key(surface,key,Qt::NoModifier,QString::fromUcs4(reinterpret_cast<const char32_t*>(&point),1),time);
        time+=2;
    }
}
// What a request needs is already checked: agent_workspace.rs and the frame the tab issued.
inline QString browser_page_call(const QString& windowName,const QString& request) {
    const auto reply=[](const QJsonObject& value){return QString::fromUtf8(QJsonDocument(value).toJson(QJsonDocument::Compact));};
    const auto refuse=[&reply](const char* error){return reply({{"ok",false},{"error",QString::fromLatin1(error)}});};
    auto* window=browser_page_window(windowName);
    auto* view=window?browser_page_view(window->contentItem()):nullptr;
    if(!view)return refuse("The page is not showing in its window.");
    const auto a=QJsonDocument::fromJson(request.toUtf8()).object();
    const auto op=a.value("op").toString();
    if(op==QStringLiteral("capture")) {
        const auto whole=window->grabWindow();
        const double ratio=whole.width()/double(window->width());
        const auto place=view->mapRectToScene(view->boundingRect());
        // All of the page on show, or the part of it an agent asked to have enlarged.
        const auto notes=a.value("notes").toObject();
        const auto region=agent_notes_region(notes,place.size());
        const auto part=QRectF((place.x()+region.x())*ratio,(place.y()+region.y())*ratio,region.width()*ratio,region.height()*ratio).toRect().intersected(whole.rect());
        if(part.isEmpty())return refuse("The page is not showing in its window.");
        const auto picture=whole.copy(part);
        double scale=qMin(region.size()==place.size()?1.0:4.0,qMin(qBound(320,a.value("max_width").toInt(1280),1920)/region.width(),qBound(200,a.value("max_height").toInt(800),1200)/region.height()));
        // Base64 of this has to fit the 4 MiB message to the adapter, with room for the rest.
        for(int tries=0;tries<6;tries++,scale*=0.7) {
            auto scaled=picture.scaled(qMax(1,qRound(region.width()*scale)),qMax(1,qRound(region.height()*scale)),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
            agent_notes_draw(scaled,notes);
            QByteArray png;
            QBuffer buffer(&png);
            buffer.open(QIODevice::WriteOnly);
            if(!scaled.save(&buffer,"PNG"))return refuse("The screenshot could not be encoded.");
            if(png.size()>2'900'000)continue;
            return reply({{"ok",true},{"image_data",QString::fromLatin1(png.toBase64())},{"image_width",scaled.width()},{"image_height",scaled.height()},
                {"window_active",window_in_front(window)}});
        }
        return refuse("The screenshot is too large to send.");
    }
    auto* surface=browser_page_surface(view);
    if(!surface)return refuse("The page cannot take input yet.");
    const QPointF at(a.value("x").toDouble(),a.value("y").toDouble());
    // Small on purpose: the engine compares click times in 32 bits on Windows.
    static QElapsedTimer clock;
    if(!clock.isValid())clock.start();
    const quint64 time=quint64(clock.elapsed())+1000;
    // Counts what agents do, so that a repeat below never follows something newer.
    static int turn=0;
    const int mine=++turn;
    if(op==QStringLiteral("move")) {
        browser_page_mouse(window,surface,QEvent::MouseMove,at,Qt::NoButton,Qt::NoButton,time);
        // The engine can let a single move go unseen: about 1 in 18 on Windows when counted.
        for(const int later:{60,180})QTimer::singleShot(later,surface,[=,held=QPointer<QQuickWindow>(window)]{
            if(turn==mine && held)browser_page_mouse(held,surface,QEvent::MouseMove,at,Qt::NoButton,Qt::NoButton,time+quint64(later));
        });
    }else if(op==QStringLiteral("click") || op==QStringLiteral("double_click")) {
        browser_page_mouse(window,surface,QEvent::MouseMove,at,Qt::NoButton,Qt::NoButton,time);
        for(int i=0;i<(op==QStringLiteral("click")?1:2);i++) {
            browser_page_mouse(window,surface,QEvent::MouseButtonPress,at,Qt::LeftButton,Qt::LeftButton,time+1+2*i);
            browser_page_mouse(window,surface,QEvent::MouseButtonRelease,at,Qt::LeftButton,Qt::NoButton,time+2+2*i);
        }
    }else if(op==QStringLiteral("scroll")) {
        const auto scene=surface->mapToScene(at);
        QWheelEvent event(at,window->mapToGlobal(scene),QPoint(0,0),QPoint(0,a.value("ticks").toInt()*120),Qt::NoButton,Qt::NoModifier,Qt::NoScrollPhase,false);
        event.setTimestamp(time);
        QCoreApplication::sendEvent(surface,&event);
    }else if(op==QStringLiteral("key")) {
        if(!browser_page_named_key(surface,a.value("key").toString(),time))return refuse("That key is not one agents can press.");
    }else if(op==QStringLiteral("text")) {
        browser_page_text(surface,a.value("text").toString(),time);
    }else return refuse("Unknown page request.");
    return reply({{"ok",true}});
}
#endif
