// Hands each request the browser engine makes to LinXTerm, which decides it by the blocking rules
// of the extensions switched on: let through, blocked, or sent elsewhere. Nothing else is changed.
#include <QtCore/QByteArray>
#include <QtCore/QUrl>
#include <QtWebEngineCore/QWebEngineUrlRequestInfo>
#include <QtWebEngineCore/QWebEngineUrlRequestInterceptor>
#include <QtWebEngineQuick/QQuickWebEngineProfile>
#include <vector>

using Decide = int (*)(const char*, size_t, const char*, size_t, const char*, size_t, const char*, size_t, int, char*, size_t, size_t*);

namespace {
class Blocker final : public QWebEngineUrlRequestInterceptor {
public:
    Blocker(Decide decide, QObject* parent) : QWebEngineUrlRequestInterceptor(parent), decide_(decide) {}
    void interceptRequest(QWebEngineUrlRequestInfo& info) override {
        const QByteArray url = info.requestUrl().toEncoded();
        const QByteArray top = info.firstPartyUrl().toEncoded();
        const QByteArray initiator = info.initiator().toEncoded();
        const QByteArray method = info.requestMethod();
        // A redirect can be a small file of the extension's own, as a data: address.
        thread_local std::vector<char> out(1 << 20);
        size_t length = 0;
        const int decision = decide_(url.constData(), size_t(url.size()), top.constData(), size_t(top.size()),
                                     initiator.constData(), size_t(initiator.size()), method.constData(), size_t(method.size()),
                                     int(info.resourceType()), out.data(), out.size(), &length);
        if (decision == 1) info.block(true);
        else if (decision == 2 && length > 0 && length <= out.size()) info.redirect(QUrl::fromEncoded(QByteArray(out.data(), qsizetype(length))));
    }
private:
    Decide decide_;
};
}

extern "C" int linxterm_hook_attach_impl(QObject* profile, Decide decide) {
    auto* quick = qobject_cast<QQuickWebEngineProfile*>(profile);
    if (!quick || !decide) return 0;
    quick->setUrlRequestInterceptor(new Blocker(decide, quick));
    return 1;
}
