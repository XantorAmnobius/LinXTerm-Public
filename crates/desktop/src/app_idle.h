#ifndef LINXTERM_APP_IDLE_H
#define LINXTERM_APP_IDLE_H
// How long LinXTerm has gone without a key, a click, the pointer moving or a wheel turning in any
// of its windows, for locking after a while unused. Only LinXTerm's own input is
// seen, through an event filter on the application; nothing of the rest of the desktop.
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QObject>
#include <algorithm>
#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

class LinxtermIdleWatch final : public QObject {
public:
    QElapsedTimer since;
    LinxtermIdleWatch() { since.start(); }
    bool eventFilter(QObject*, QEvent* event) override {
        switch (event->type()) {
        case QEvent::KeyPress:
        case QEvent::MouseButtonPress:
        case QEvent::MouseMove:
        case QEvent::Wheel:
        case QEvent::TouchBegin:
        case QEvent::TabletPress:
            since.restart();
            break;
        default:
            break;
        }
        return false;
    }
};

inline LinxtermIdleWatch* linxterm_idle_watch() {
    static LinxtermIdleWatch* watch = nullptr;
    if (!watch && QCoreApplication::instance()) {
        watch = new LinxtermIdleWatch();
        QCoreApplication::instance()->installEventFilter(watch);
    }
    return watch;
}

inline double app_idle_seconds() {
    auto* watch = linxterm_idle_watch();
    double idle = watch ? watch->since.elapsed() / 1000.0 : 0.0;
#ifdef Q_OS_WIN
    // A remote desktop, and Chrome or Firefox in a tab, take keys and clicks in windows of their own
    // inside LinXTerm's, which Qt never sees. While LinXTerm is in front, what this computer was last
    // given counts: without it, LinXTerm locked while a remote desktop was being used.
    DWORD process = 0;
    const HWND front = GetForegroundWindow();
    if (front) GetWindowThreadProcessId(front, &process);
    LASTINPUTINFO last{};
    last.cbSize = sizeof(last);
    if (process == GetCurrentProcessId() && GetLastInputInfo(&last))
        idle = std::min(idle, double(DWORD(GetTickCount() - last.dwTime)) / 1000.0);
#endif
    return idle;
}
#endif
