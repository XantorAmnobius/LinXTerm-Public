#ifndef LINXTERM_FUN_SURFACE_H
#define LINXTERM_FUN_SURFACE_H

#include <QDate>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSGImageNode>
#include <QScreen>
#include <QTimer>
#include <QtQml>
#include "aquarium_scene.h"
#include "bug_scene.h"
#include "code_scene.h"
#include "crt_scene.h"
#include "dns_scene.h"
#include "fubar_scene.h"
#include "fun_pictures.h"
#include "holiday_scene.h"
#include "id10t_scene.h"
#include "layer8_scene.h"
#include "leet_scene.h"
#include "melt_scene.h"
#include "pebkac_scene.h"
#include "picnic_scene.h"
#include "reboot_scene.h"
#include "shipping_scene.h"
#include "space_scene.h"

// The source is one frame of our own Qt scene. Never read the desktop or a
// native child window. No file, image URL or clipboard entry outlives the joke.
class FunSurface : public QQuickItem {
    Q_OBJECT
    Q_PROPERTY(bool playing READ isPlaying NOTIFY playingChanged)
public:
    explicit FunSurface(QQuickItem *parent = nullptr) : QQuickItem(parent) {
        setAcceptedMouseButtons(Qt::NoButton);
        setFlag(ItemHasContents);
        // Ends it also where the screen asks for no pictures, as behind another window on a Mac.
        end.setSingleShot(true);
        connect(&end, &QTimer::timeout, this, &FunSurface::finish);
    }
    bool isPlaying() const { return playing; }

    // Called at every refresh of the screen while it plays.
    Q_INVOKABLE void step() {
        if (!playing) return;
        if (pictures.now() >= duration) finish();
        else if (pictures.take(shown, time)) {
            fresh = true;
            update();
        }
    }

    Q_INVOKABLE bool begin(QQuickWindow *host, const QString &effect, const QVariantMap &rails, bool still) {
        clear();
        if (!host || !host->isVisible() || host->size().isEmpty()) return false;
        QImage picture = host->grabWindow();
        if (picture.isNull()) return false;
        picture.setDevicePixelRatio(1);
        if (picture.width() > 1600 || picture.height() > 1000)
            picture = picture.scaled(1600, 1000, Qt::KeepAspectRatio, Qt::SmoothTransformation);
        if (picture.isNull()) return false;
        if (effect == "christmas" || effect == "newyear") {
            holiday.prepare(picture, effect == "newyear", rails.value("year", QDate::currentDate().year()).toInt());
            play(holiday, still);
        } else if (effect == "fubar") {
            wreck.prepare(picture, rails);
            play(wreck, still);
        } else if (effect == "id10t") {
            lab.prepare(picture);
            play(lab, still);
        } else if (effect == "layer8") {
            tower.prepare(picture);
            play(tower, still);
        } else if (effect == "picnic") {
            picnic.prepare(picture, rails, host->size());
            play(picnic, still);
        } else if (effect == "pebkac") {
            desk.prepare(picture);
            play(desk, still);
        } else if (effect == "dns") {
            cabinet.prepare(picture, rails);
            play(cabinet, still);
        } else if (effect == "reboot") {
            reboot.prepare(picture);
            play(reboot, still);
        } else if (effect == "shipping") {
            shipping.prepare(picture, rails, host->size());
            play(shipping, still);
        } else if (effect == "leet") {
            leet.prepare(picture, rails, host->size());
            play(leet, still);
        } else if (effect == "answer") {
            space.prepare(picture);
            play(space, still);
        } else if (effect == "calm") {
            tank.prepare(picture, rails, host->size());
            play(tank, still);
        } else if (effect == "virus") {
            bugs.prepare(picture, rails, host->size());
            play(bugs, still);
        } else if (effect == "crt" || effect == "modem") {
            monitor.prepare(picture, effect == "modem");
            play(monitor, still);
        } else if (effect == "rain" || effect == "collapse") {
            code.prepare(picture, effect == "collapse");
            play(code, still);
        } else {
            melt.prepare(picture, effect == "steel", rails, host->size());
            play(melt, still);
        }
        return true;
    }

    Q_INVOKABLE void clear() {
        end.stop();
        pictures.stop();
        setPlaying(false);
        shown = QImage();
        fresh = true;
        update();
        melt = MeltScene();
        code = CodeScene();
        monitor = CrtScene();
        bugs = BugScene();
        tank = AquariumScene();
        space = SpaceScene();
        leet = LeetScene();
        shipping = ShippingScene();
        reboot = RebootScene();
        cabinet = DnsScene();
        desk = PebkacScene();
        picnic = PicnicScene();
        tower = Layer8Scene();
        lab = Id10tScene();
        wreck = FubarScene();
        holiday = HolidayScene();
        time = 0;
    }
    Q_INVOKABLE void pointer(qreal x, qreal y) {
        if (!playing || width() <= 0 || height() <= 0 || !space.empty() || !shipping.empty()) return;
        if (!holiday.empty()) holiday.touch(x / width(), y / height(), time);
        else if (!wreck.empty()) wreck.touch(x / width(), y / height(), time);
        else if (!lab.empty()) lab.touch(time);
        else if (!tower.empty()) tower.touch(x / width(), y / height(), time);
        else if (!picnic.empty()) picnic.touch(x / width(), y / height(), time);
        else if (!desk.empty()) desk.touch(x / width(), y / height(), time);
        else if (!cabinet.empty()) cabinet.touch(x / width(), y / height(), time);
        else if (!reboot.empty()) reboot.touch(x / width(), y / height(), time);
        else if (!leet.empty()) leet.touch(x / width(), y / height(), time);
        else if (!tank.empty()) tank.touch(x / width(), y / height(), time);
        else if (!bugs.empty()) bugs.touch(x / width(), y / height(), time);
        else if (!monitor.empty()) monitor.touch(x / width(), y / height(), time);
        else if (!code.empty()) code.touch(x / width(), y / height(), time);
        else melt.touch(x / width(), y / height(), time);
        pictures.touch(x / width(), y / height(), time);
    }
    // For the window's check: how even it was.
    Q_INVOKABLE QVariantMap rhythm() const {
        return {{"shown", pictures.shown()}, {"late", pictures.late()}, {"pace", pictures.pace()}};
    }
    Q_INVOKABLE double seconds() const { return time; }
    Q_INVOKABLE double lastRipple() const { return code.lastRipple(); }
    Q_INVOKABLE double lastDodge() const { return bugs.lastMove(); }
    Q_INVOKABLE double lastCurrent() const { return tank.lastCurrent(); }
    Q_INVOKABLE double lastDecode() const { return leet.lastDecode(); }
    Q_INVOKABLE int translatedLabels() const { return leet.labelCount(); }
    Q_INVOKABLE bool packedToolbar() const { return shipping.hasToolbar(); }
    Q_INVOKABLE double lastFlashlight() const { return reboot.lastMove(); }
    Q_INVOKABLE double lastCableMove() const { return cabinet.lastMove(); }
    Q_INVOKABLE double lastLensMove() const { return desk.lastMove(); }
    Q_INVOKABLE double lastAntMove() const { return picnic.lastMove(); }
    Q_INVOKABLE int picnicIcons() const { return picnic.iconCount(); }
    Q_INVOKABLE double lastHelmetMove() const { return tower.lastMove(); }
    Q_INVOKABLE double lastWheelMove() const { return lab.lastMove(); }
    Q_INVOKABLE int firmwareProgress() const { return lab.percent(time); }
    Q_INVOKABLE double lastPaperMove() const { return wreck.lastMove(); }
    Q_INVOKABLE double lastHolidayMove() const { return holiday.lastMove(); }
    Q_INVOKABLE int calendarYear() const { return holiday.empty() ? 0 : holiday.yearShown(time); }
    Q_INVOKABLE double cornerLift() const { return wreck.empty() ? 0 : wreck.lift(time); }
    Q_INVOKABLE int onlineFloors() const { return tower.online(time); }
    Q_INVOKABLE int floatingIcons() const { return tank.iconCount(); }
    Q_INVOKABLE QString monitorStage() const { return monitor.empty() ? QString() : monitor.stage(time); }
    Q_INVOKABLE bool hasPicture() const {
        return !melt.empty() || !code.empty() || !monitor.empty() || !bugs.empty() ||
               !tank.empty() || !space.empty() || !leet.empty() || !shipping.empty() || !reboot.empty() ||
               !cabinet.empty() || !desk.empty() || !picnic.empty() || !tower.empty() || !lab.empty() ||
               !wreck.empty() || !holiday.empty();
    }

signals:
    void finished();
    void playingChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override {
        auto *node = static_cast<QSGImageNode *>(old);
        if (shown.isNull()) {
            delete node;
            return nullptr;
        }
        const bool made = !node;
        if (made) {
            node = window()->createImageNode();
            node->setOwnsTexture(true);
            node->setFiltering(QSGTexture::Linear);
        }
        if (made || fresh) node->setTexture(window()->createTextureFromImage(shown, QQuickWindow::TextureIsOpaque));
        fresh = false;
        node->setRect(boundingRect());
        return node;
    }

private:
    static double stillTime(const MeltScene &scene) { return scene.warmup() + 2.8; }
    template <class Scene> static double stillTime(const Scene &scene) { return scene.stillTime(); }
    template <class Scene> void play(Scene &scene, bool still) {
        duration = scene.duration();
        time = still ? stillTime(scene) : 0;
        shown = scene.frame(time);
        fresh = true;
        update();
        if (still) return;
        const double rate = window() && window()->screen() ? window()->screen()->refreshRate() : 60;
        pictures.start(scene, duration, 1 / std::clamp(rate, 30., 240.));
        end.start(int(duration * 1000) + 500);
        setPlaying(true);
    }
    void finish() {
        if (!playing) return;
        setPlaying(false);
        emit finished();
    }
    void setPlaying(bool now) {
        if (playing == now) return;
        playing = now;
        emit playingChanged();
    }

    FunPictures pictures;
    QTimer end;
    QImage shown;
    bool playing = false, fresh = false;
    double time = 0, duration = 0;
    MeltScene melt;
    CodeScene code;
    CrtScene monitor;
    BugScene bugs;
    AquariumScene tank;
    SpaceScene space;
    LeetScene leet;
    ShippingScene shipping;
    RebootScene reboot;
    DnsScene cabinet;
    PebkacScene desk;
    PicnicScene picnic;
    Layer8Scene tower;
    Id10tScene lab;
    FubarScene wreck;
    HolidayScene holiday;
};

inline void initialize_fun_surface() {
    qmlRegisterType<FunSurface>("LinXTerm.Fun", 1, 0, "FunSurface");
}
#endif
