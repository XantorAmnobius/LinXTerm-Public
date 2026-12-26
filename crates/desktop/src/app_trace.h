#ifndef LINXTERM_APP_TRACE_H
#define LINXTERM_APP_TRACE_H
// Qt's own messages and the system's details for a trace. While a trace records,
// Qt's warnings and errors, QML's included, are kept here for the window to take into the trace,
// which makes them safe first. Every message still goes on to where it went before: LinXTerm's
// checks read QML's messages from the console.
#include <QByteArray>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMutex>
#include <QScreen>
#include <QString>
#include <QStringList>
#include <QSysInfo>
#include <QThread>
#include <atomic>

inline std::atomic<bool>& linxterm_trace_on() {
    static std::atomic<bool> on{false};
    return on;
}
inline QMutex& linxterm_trace_mutex() {
    static QMutex mutex;
    return mutex;
}
inline QStringList& linxterm_trace_messages() {
    static QStringList messages;
    return messages;
}
inline QtMessageHandler& linxterm_trace_earlier() {
    static QtMessageHandler earlier = nullptr;
    return earlier;
}

inline void linxterm_trace_handler(QtMsgType type, const QMessageLogContext& context, const QString& message) {
    // Only what can point at a problem: QML's console.log is left out.
    if (linxterm_trace_on().load() && type != QtDebugMsg && type != QtInfoMsg) {
        const char* level = type == QtWarningMsg ? "warning" : type == QtCriticalMsg ? "critical" : "fatal";
        QJsonObject line{{"level", level}, {"text", message.left(2000)}};
        if (context.category && qstrcmp(context.category, "default") != 0)
            line.insert("category", QString::fromLatin1(context.category));
        if (QThread::currentThread() != qApp->thread())
            line.insert("thread", "other");
        QMutexLocker lock(&linxterm_trace_mutex());
        // Bounded between the window's looks, which come four times a second.
        if (linxterm_trace_messages().size() < 500)
            linxterm_trace_messages().append(QString::fromUtf8(QJsonDocument(line).toJson(QJsonDocument::Compact)));
    }
    if (linxterm_trace_earlier())
        linxterm_trace_earlier()(type, context, message);
}

// Starts or stops keeping Qt's messages; the handler is put in once and stays.
inline bool set_qt_trace(bool on) {
    static bool installed = false;
    if (!installed) {
        installed = true;
        linxterm_trace_earlier() = qInstallMessageHandler(linxterm_trace_handler);
    }
    linxterm_trace_on().store(on);
    if (!on) {
        QMutexLocker lock(&linxterm_trace_mutex());
        linxterm_trace_messages().clear();
    }
    return on;
}

// Qt's messages since the last look, as a JSON array.
inline QString take_qt_messages() {
    QStringList taken;
    {
        QMutexLocker lock(&linxterm_trace_mutex());
        taken.swap(linxterm_trace_messages());
    }
    return QStringLiteral("[") + taken.join(QStringLiteral(",")) + QStringLiteral("]");
}

// The system as Qt sees it: versions, processor, screens. Nothing that names the person.
inline QString trace_system() {
    QJsonArray screens;
    for (QScreen* screen : QGuiApplication::screens()) {
        const QRect geometry = screen->geometry();
        screens.append(QJsonObject{{"width", geometry.width()}, {"height", geometry.height()},
            {"scale", screen->devicePixelRatio()}, {"dpi", screen->logicalDotsPerInch()},
            {"refresh", screen->refreshRate()}, {"primary", screen == QGuiApplication::primaryScreen()}});
    }
    QJsonObject system{{"product", QSysInfo::prettyProductName()}, {"kernel", QSysInfo::kernelType() + " " + QSysInfo::kernelVersion()},
        {"cpu", QSysInfo::currentCpuArchitecture()}, {"abi", QSysInfo::buildAbi()}, {"qt_runtime", QString::fromLatin1(qVersion())},
        {"qt_built", QStringLiteral(QT_VERSION_STR)}, {"platform", QGuiApplication::platformName()}, {"cores", QThread::idealThreadCount()},
        {"screens", screens}};
    return QString::fromUtf8(QJsonDocument(system).toJson(QJsonDocument::Compact));
}
#endif
