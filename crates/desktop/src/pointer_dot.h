#ifndef LINXTERM_POINTER_DOT_H
#define LINXTERM_POINTER_DOT_H
#include <QCursor>
#include <QPainter>
#include <QPixmap>
#include <QQuickItem>
#include <QQuickWindow>
#include <QtQml>

// A pointer that is one small dot, for a desktop that shows a pointer of its own. Qt
// has no such shape, so it is drawn: dark, with a light ring, to show on either. It is the system's
// own pointer, not a picture following it, so it is never behind the mouse. Laid over what it is for,
// it takes no clicks and no movement.
class PointerDot : public QQuickItem {
    Q_OBJECT
    Q_PROPERTY(bool shown READ shown WRITE setShown NOTIFY shownChanged)
public:
    explicit PointerDot(QQuickItem* parent = nullptr) : QQuickItem(parent) {}
    bool shown() const { return on; }
    void setShown(bool value) {
        if (value == on) return;
        on = value;
        apply();
        emit shownChanged();
    }
signals:
    void shownChanged();
protected:
    void itemChange(ItemChange change, const ItemChangeData& data) override {
        QQuickItem::itemChange(change, data);
        if (change == ItemSceneChange || change == ItemDevicePixelRatioHasChanged) apply();
    }
private:
    void apply() {
        if (!on) {
            unsetCursor();
            return;
        }
        const qreal ratio = window() ? window()->effectiveDevicePixelRatio() : 1.0;
        // The point is given in whole units and lands on this real pixel, so the dot is drawn around it.
        const int point = 5, middlePixel = qRound(point * ratio), side = middlePixel * 2 + 1;
        QPixmap picture(side, side);
        picture.fill(Qt::transparent);
        QPainter painter(&picture);
        painter.setRenderHint(QPainter::Antialiasing);
        const QPointF middle(side / 2.0, side / 2.0);
        painter.setPen(Qt::NoPen);
        painter.setBrush(QColor(255, 255, 255));
        painter.drawEllipse(middle, 4.0 * ratio, 4.0 * ratio);
        painter.setBrush(QColor(20, 20, 20));
        painter.drawEllipse(middle, 2.75 * ratio, 2.75 * ratio);
        painter.end();
        picture.setDevicePixelRatio(ratio);
        setCursor(QCursor(picture, point, point));
    }
    bool on = false;
};

inline void initialize_pointer_dot() {
    qmlRegisterType<PointerDot>("LinXTerm.Pointer", 1, 0, "PointerDot");
}
#endif
