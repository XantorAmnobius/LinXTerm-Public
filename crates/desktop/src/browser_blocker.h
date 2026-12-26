#ifndef LINXTERM_BROWSER_BLOCKER_H
#define LINXTERM_BROWSER_BLOCKER_H
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QLibrary>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QtQml/qqml.h>
#include "app_branding.h"

// LinXTerm's decision on one of the browser's requests, by the extensions' blocking rules: 0 lets
// it through, 1 blocks it, 2 sends it to the address written to `out`. In browser_bridge.rs.
extern "C" int linxterm_dnr_decide(const char* url, size_t url_len, const char* top, size_t top_len,
                                   const char* initiator, size_t initiator_len, const char* method, size_t method_len,
                                   int kind, char* out, size_t out_cap, size_t* out_len);


// Puts LinXTerm's decisions on a browser profile's requests, through the hook library that comes
// with the browser component: LinXTerm itself does not link the browser engine.
class BrowserBlocker : public QObject {
    Q_OBJECT
    Q_PROPERTY(QObject* profile READ profile WRITE setProfile NOTIFY profileChanged)
    Q_PROPERTY(bool attached READ attached NOTIFY attachedChanged)
    Q_PROPERTY(QString problem READ problem NOTIFY attachedChanged)
public:
    explicit BrowserBlocker(QObject* parent = nullptr) : QObject(parent) {}
    QObject* profile() const { return profile_; }
    bool attached() const { return attached_; }
    QString problem() const { return problem_; }
    void setProfile(QObject* profile) {
        if (profile_ == profile) return;
        profile_ = profile;
        emit profileChanged();
        if (profile && !attached_) attach(profile);
    }
signals:
    void profileChanged();
    void attachedChanged();
private:
    static QStringList places() {
        QStringList list;
        const QString chosen = qEnvironmentVariable("LINXTERM_BROWSER_HOOK");
        if (!chosen.isEmpty()) list << chosen;
#ifdef Q_OS_WIN
        const QString name = QStringLiteral("linxterm_browser_hook.dll");
#elif defined(Q_OS_MACOS)
        const QString name = QStringLiteral("liblinxterm_browser_hook.dylib");
#else
        const QString name = QStringLiteral("liblinxterm_browser_hook.so");
#endif
        if (!linxterm_browser_folder().isEmpty()) list << linxterm_browser_folder() + QLatin1Char('/') + name;
        const QString here = QCoreApplication::applicationDirPath();
        // Beside the program, in the Qt a Linux build carries in its qt folder, or among a Mac app's libraries.
        list << here + QLatin1Char('/') + name << here + QStringLiteral("/qt/lib/") + name << here + QStringLiteral("/../Frameworks/") + name;
        return list;
    }
    void attach(QObject* profile) {
        using Attach = int (*)(void*, decltype(&linxterm_dnr_decide));
        problem_ = QStringLiteral("LinXTerm's browser hook is not in the browser component, so extensions' blocking rules are not applied.");
        for (const QString& place : places()) {
            if (!QFile::exists(place)) continue;
            auto* library = new QLibrary(QDir::cleanPath(place), this);
            auto version = reinterpret_cast<int (*)()>(library->resolve("linxterm_hook_version"));
            auto attach = reinterpret_cast<Attach>(library->resolve("linxterm_hook_attach"));
            if (!version || !attach || version() != 1) {
                problem_ = QStringLiteral("The browser hook could not be loaded: ") + library->errorString();
                continue;
            }
            attached_ = attach(profile, &linxterm_dnr_decide) == 1;
            problem_ = attached_ ? QString() : QStringLiteral("The browser hook did not take this profile.");
            break;
        }
        emit attachedChanged();
    }
    QPointer<QObject> profile_;
    bool attached_ = false;
    QString problem_;
};

inline void initialize_browser_blocker() {
    qmlRegisterType<BrowserBlocker>("LinXTerm.Blocker", 1, 0, "BrowserBlocker");
}
#endif
