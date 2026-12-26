#ifndef LINXTERM_APP_BRANDING_H
#define LINXTERM_APP_BRANDING_H
#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QLibraryInfo>
#include <QIcon>
#include <QString>
#include <QDir>
#include <QStandardPaths>
#include <QUrl>
#include <QFontDatabase>
#include <QFontInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQuickWindow>
#include <QOffscreenSurface>
#include <QOpenGLContext>
#include <QOpenGLFunctions>
#include <QSGRendererInterface>
#include <qqml.h>
inline QFont linxterm_platform_font() {
    auto font=QFontDatabase::systemFont(QFontDatabase::GeneralFont);
#ifndef Q_OS_MACOS
#ifdef Q_OS_WIN
    const auto preferred=QStringLiteral("Segoe UI");
#else
    const auto preferred=QStringLiteral("Noto Sans");
#endif
    if(QFontDatabase::families().contains(preferred,Qt::CaseInsensitive))font.setFamily(preferred);
#endif
    return font;
}
inline QString ui_font_catalog() {
    const auto font=linxterm_platform_font();
    const QJsonObject info{{"families",QJsonArray::fromStringList(QFontDatabase::families())},
        {"default_family",QFontInfo(font).family()},{"render_type",int(QQuickWindow::textRenderType())}};
    return QString::fromUtf8(QJsonDocument(info).toJson(QJsonDocument::Compact));
}
inline void apply_ui_font(const QString& preferences) {
    const auto p=QJsonDocument::fromJson(preferences.toUtf8()).object();
    auto font=linxterm_platform_font();
    const auto requested=p.value("ui_font_family").toString();
    if(!requested.isEmpty() && QFontDatabase::families().contains(requested,Qt::CaseInsensitive))font.setFamily(requested);
    font.setStyleName(QString());
    font.setPixelSize(qBound(10,p.value("ui_font_size").toInt(12),22));
    font.setWeight(QFont::Weight(qBound(100,p.value("ui_font_weight").toInt(400),900)));
    font.setItalic(p.value("ui_font_italic").toBool());
    const auto rendering=p.value("ui_text_rendering").toString(QStringLiteral("native"));
    font.setHintingPreference(rendering==QStringLiteral("native") ? QFont::PreferFullHinting : QFont::PreferDefaultHinting);
    QQuickWindow::setTextRenderType(rendering==QStringLiteral("qt") ? QQuickWindow::QtTextRendering : QQuickWindow::NativeTextRendering);
    QGuiApplication::setFont(font);
}
inline QString default_download_url(const QString& remoteName) {
    QString name=remoteName;
    for(int i=0;i<name.size();++i) {
        if(name[i].isNull() || name[i]=='/' || name[i]=='\\' || name[i].unicode()<32) name[i]='_';
#ifdef Q_OS_WIN
        if(QStringLiteral("<>:\"|?*").contains(name[i])) name[i]='_';
#endif
    }
    if(name.isEmpty() || name==QStringLiteral(".") || name==QStringLiteral("..")) name=QStringLiteral("download");
    return QUrl::fromLocalFile(QDir(QStandardPaths::writableLocation(QStandardPaths::DownloadLocation)).filePath(name)).toString();
}
inline QString qt_runtime_version() { return QString::fromLatin1(qVersion()); }
// Before the application exists, and only when the engine is there, so that a copy without the
// browser starts exactly as it would otherwise. Its QML files are not linked in: see BrowserEngine.qml.
// Where the browser component is, once enable_browser_engine has found it.
inline QString& linxterm_browser_folder() { static QString folder; return folder; }
inline bool enable_browser_engine(bool found, const QString& folder) {
#ifndef Q_OS_WIN
    found = QFile::exists(QLibraryInfo::path(QLibraryInfo::QmlImportsPath) + QStringLiteral("/QtWebEngine/qmldir"));
#endif
    if (!found) return false;
    linxterm_browser_folder() = folder;
    QCoreApplication::setAttribute(Qt::AA_ShareOpenGLContexts);
#ifdef Q_OS_WIN
    qputenv("QT_D3DCREATE_MULTITHREADED", "1");
    const auto setting = [&folder](const char* name, const char* within) {
        qputenv(name, QDir::toNativeSeparators(folder + QLatin1Char('/') + QLatin1String(within)).toLocal8Bit());
    };
    setting("QML_IMPORT_PATH", "qml");
    setting("QTWEBENGINEPROCESS_PATH", "QtWebEngineProcess.exe");
    setting("QTWEBENGINE_RESOURCES_PATH", "resources");
    setting("QTWEBENGINE_LOCALES_PATH", "translations/qtwebengine_locales");
#else
    // Whether the browser uses the graphics card follows the drawing choice: see apply_drawing.
    Q_UNUSED(folder);
#endif
    return true;
}
// How the window is drawn. A real graphics card draws by default. A virtual one, in a virtual
// machine, is used only when chosen: their drivers refused the browser engine's buffers, leaving
// pages empty. Without either, everything draws in software. QT_QUICK_BACKEND and
// QTWEBENGINE_CHROMIUM_FLAGS, when set, still choose for themselves.
struct LinxDrawing { QString choice, kind = QStringLiteral("none"), device; bool graphics = false; };
inline LinxDrawing& linxterm_drawing() { static LinxDrawing drawing; return drawing; }
inline void linxterm_probe_graphics(LinxDrawing& drawing) {
    QOffscreenSurface surface;
    surface.create();
    QOpenGLContext context;
    if (!surface.isValid() || !context.create() || !context.makeCurrent(&surface)) return;
    const auto* name = reinterpret_cast<const char*>(context.functions()->glGetString(GL_RENDERER));
    drawing.device = QString::fromLatin1(name ? name : "").simplified().left(200);
    context.doneCurrent();
    const auto lower = drawing.device.toLower();
    static const char* software[] = {"llvmpipe", "softpipe", "swrast", "software rasterizer", "gdi generic", "basic render driver", "swiftshader"};
    static const char* virtualCards[] = {"svga3d", "virgl", "vmware", "virtualbox", "parallels", "hyper-v", "remote display adapter", "virtio", "qxl", "bochs"};
    if (drawing.device.isEmpty()) return;
    drawing.kind = QStringLiteral("real");
    for (const char* word : software) if (lower.contains(QLatin1String(word))) { drawing.kind = QStringLiteral("software"); return; }
    for (const char* word : virtualCards) if (lower.contains(QLatin1String(word))) { drawing.kind = QStringLiteral("virtual"); return; }
}
inline void apply_drawing(const QString& choice) {
    auto& drawing = linxterm_drawing();
    drawing.choice = choice;
    linxterm_probe_graphics(drawing);
    const bool available = drawing.kind == QStringLiteral("real") || drawing.kind == QStringLiteral("virtual");
    drawing.graphics = choice == QStringLiteral("graphics") ? available
        : choice == QStringLiteral("software") ? false : drawing.kind == QStringLiteral("real");
#ifdef Q_OS_WIN
    // Qt draws the next frame when the screen is refreshed, and a screen that is asleep never is. With anything
    // moving in the window, every QML timer waits for the next frame: LinXTerm did not lock itself, poll reports or
    // answer agents until the screen woke. Without this wait the graphics card sets the pace.
    if (!qEnvironmentVariableIsSet("QT_D3D_NO_VBLANK_THREAD")) qputenv("QT_D3D_NO_VBLANK_THREAD", "1");
#endif
    if (drawing.graphics) return;
    if (!qEnvironmentVariableIsSet("QT_QUICK_BACKEND")) QQuickWindow::setGraphicsApi(QSGRendererInterface::Software);
    if (!qEnvironmentVariableIsSet("QTWEBENGINE_CHROMIUM_FLAGS")) qputenv("QTWEBENGINE_CHROMIUM_FLAGS", "--disable-gpu");
}
// The browser engine's own switches, added to whatever the drawing chose or the person set: read
// when the engine first starts, so before any page opens (the proxy router).
inline void add_browser_flags(const QString& flags) {
    if (flags.isEmpty()) return;
    const QByteArray current = qgetenv("QTWEBENGINE_CHROMIUM_FLAGS");
    qputenv("QTWEBENGINE_CHROMIUM_FLAGS", current.isEmpty() ? flags.toUtf8() : current + ' ' + flags.toUtf8());
}
inline QString drawing_status() {
    const auto& drawing = linxterm_drawing();
    QString api = QStringLiteral("not drawn yet");
    for (QWindow* window : QGuiApplication::topLevelWindows()) {
        auto* quick = qobject_cast<QQuickWindow*>(window);
        if (!quick || !quick->rendererInterface()) continue;
        switch (quick->rendererInterface()->graphicsApi()) {
        case QSGRendererInterface::Software: api = QStringLiteral("software"); break;
        case QSGRendererInterface::OpenGL: api = QStringLiteral("OpenGL"); break;
        case QSGRendererInterface::Direct3D11: api = QStringLiteral("Direct3D 11"); break;
        case QSGRendererInterface::Vulkan: api = QStringLiteral("Vulkan"); break;
        case QSGRendererInterface::Metal: api = QStringLiteral("Metal"); break;
        default: api = QStringLiteral("the graphics card"); break;
        }
        break;
    }
    const QJsonObject info{{"choice", drawing.choice}, {"kind", drawing.kind}, {"device", drawing.device},
        {"graphics", drawing.graphics && api != QStringLiteral("software")}, {"api", api},
        {"available", drawing.kind == QStringLiteral("real") || drawing.kind == QStringLiteral("virtual")}};
    return QString::fromUtf8(QJsonDocument(info).toJson(QJsonDocument::Compact));
}
inline void initialize_branding() {
#ifdef Q_OS_MACOS
    // Menlo is on every Mac. Without it, text for one of these fonts is drawn in letters of different widths.
    for(const auto* missing:{"monospace","DejaVu Sans Mono","Consolas"}) QFont::insertSubstitution(QString::fromLatin1(missing),QStringLiteral("Menlo"));
#endif
    // Explicit registration also supports Qt 6.4's resource-module lookup.
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/Density.qml")),
        "LinXTerm.Style",1,0,"Density");
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/MacKeys.qml")),
        "LinXTerm.Style",1,0,"MacKeys");
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/Typography.qml")),
        "LinXTerm.Style",1,0,"Typography");
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/Theme.qml")),
        "LinXTerm.Style",1,0,"Theme");
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/Tracer.qml")),
        "LinXTerm.Style",1,0,"Tracer");
    qmlRegisterSingletonType(QUrl(QStringLiteral("qrc:/qt/qml/app/linxterm/qml/WebPages.qml")),
        "LinXTerm.Style",1,0,"WebPages");
    QGuiApplication::setApplicationName(QStringLiteral("LinXTerm"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("LinXTerm"));
    QGuiApplication::setDesktopFileName(QStringLiteral("linxterm"));
    QGuiApplication::setWindowIcon(QIcon(QStringLiteral(":/linxterm/linxterm.png")));
}
#endif
