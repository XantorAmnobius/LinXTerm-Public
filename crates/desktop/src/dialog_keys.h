#ifndef LINXTERM_DIALOG_KEYS_H
#define LINXTERM_DIALOG_KEYS_H
// A guard rather than #pragma once: the build reaches this file by two paths.
// Enter and Escape for every dialog. Qt Quick's dialogs leave Enter unused, and QML cannot watch a
// popup's keys, so this watches the dialog's own item: it sees only a key that nothing inside the
// dialog used. UiDialog decides which button that presses. It also puts the keyboard focus in the
// dialog's first text field, or with none its first control, when the dialog opens with the focus
// somewhere else.
#include <QtCore/QObject>
#include <QtCore/QPointer>
#include <QtGui/QKeyEvent>
#include <QtQml/qqml.h>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>

class DialogKeys : public QObject {
    Q_OBJECT
    Q_PROPERTY(QObject* target READ target WRITE setTarget NOTIFY targetChanged)
public:
    explicit DialogKeys(QObject* parent = nullptr) : QObject(parent) {}
    QObject* target() const { return dialog; }
    void setTarget(QObject* value) {
        if (dialog == value) return;
        if (dialog) disconnect(dialog, nullptr, this, nullptr);
        dialog = value;
        if (dialog) {
            connect(dialog, SIGNAL(aboutToShow()), this, SLOT(watch()));
            connect(dialog, SIGNAL(opened()), this, SLOT(placeFocus()));
        }
        emit targetChanged();
    }
    // A text field that answers Return itself, with an onAccepted handler, keeps doing so alone.
    static bool answersReturn(QObject* field) {
        struct Peek : QObject { int count(const char* signal) const { return receivers(signal); } };
        return static_cast<const Peek*>(field)->count(SIGNAL(accepted())) > 0;
    }
signals:
    void targetChanged();
    void enterPressed();
    void escapePressed();
public slots:
    void watch() {
        QQuickItem* item = popupItem();
        if (!item || item == watched) return;
        if (watched) watched->removeEventFilter(this);
        watched = item;
        watched->installEventFilter(this);
    }
    void placeFocus() {
        QQuickItem* item = popupItem();
        if (!item || !item->window()) return;
        QQuickItem* focused = item->window()->activeFocusItem();
        if (focused && focused != item && item->isAncestorOf(focused)) return;
        if (QQuickItem* field = firstField(item)) field->forceActiveFocus(Qt::PopupFocusReason);
        // With no text field, the first control Tab reaches: on the dialog itself, a
        // screen reader had only an unnamed group to say.
        else if (QQuickItem* control = firstStop(item)) control->forceActiveFocus(Qt::TabFocusReason);
        else item->forceActiveFocus(Qt::PopupFocusReason);
    }
protected:
    bool eventFilter(QObject* object, QEvent* event) override {
        if (object != watched || event->type() != QEvent::KeyPress || !dialog || !dialog->property("opened").toBool())
            return QObject::eventFilter(object, event);
        auto* key = static_cast<QKeyEvent*>(event);
        if ((key->modifiers() & ~Qt::KeypadModifier) != Qt::NoModifier) return false;
        if (key->key() == Qt::Key_Escape) {
            emit escapePressed();
            return true;
        }
        if (key->key() != Qt::Key_Return && key->key() != Qt::Key_Enter) return false;
        QQuickItem* focused = watched->window() ? watched->window()->activeFocusItem() : nullptr;
        if (focused && watched->isAncestorOf(focused)) {
            // Enter on a button presses that button, as Space does.
            if (focused->inherits("QQuickButton")) {
                QMetaObject::invokeMethod(focused, "clicked");
                return true;
            }
            if (focused->inherits("QQuickTextInput") && answersReturn(focused)) return true;
        }
        emit enterPressed();
        return true;
    }
private:
    QQuickItem* popupItem() const {
        if (!dialog) return nullptr;
        auto* content = qvariant_cast<QQuickItem*>(dialog->property("contentItem"));
        return content ? content->parentItem() : nullptr;
    }
    static QQuickItem* firstField(QQuickItem* item) {
        const auto children = item->childItems();
        for (QQuickItem* child : children) {
            if (!child->isVisible() || !child->isEnabled()) continue;
            if ((child->inherits("QQuickTextInput") || child->inherits("QQuickTextEdit")) && !child->property("readOnly").toBool()
                && (child->flags() & QQuickItem::ItemAcceptsInputMethod))
                return child;
            if (QQuickItem* found = firstField(child)) return found;
        }
        return nullptr;
    }
    static QQuickItem* firstStop(QQuickItem* item) {
        QQuickItem* next = item;
        for (int i = 0; i < 500; i++) {
            next = next->nextItemInFocusChain(true);
            if (!next || next == item || !item->isAncestorOf(next))
                return nullptr;
            if (next->isVisible() && next->isEnabled() && next->activeFocusOnTab())
                return next;
        }
        return nullptr;
    }
    QPointer<QObject> dialog;
    QPointer<QQuickItem> watched;
};

inline void initialize_dialog_keys() {
    qmlRegisterType<DialogKeys>("LinXTerm.Dialogs", 1, 0, "DialogKeys");
}
#endif
