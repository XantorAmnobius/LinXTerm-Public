#ifndef LINXTERM_APP_CLIPBOARD_H
#define LINXTERM_APP_CLIPBOARD_H
#include <QClipboard>
#include <QGuiApplication>
#include <QMimeData>
#include <QString>
#include <QStringList>

// Text copied in LinXTerm goes on the clipboard as plain text only. Copying through
// a text item also offered an HTML version, in which each line became a paragraph, so programs that
// paste HTML (mail, chat, browsers) showed an empty line between lines.
inline bool set_plain_clipboard(const QString& text) {
    QClipboard* clipboard = QGuiApplication::clipboard();
    if (!clipboard) return false;
    auto* data = new QMimeData();
    data->setText(text);
    clipboard->setMimeData(data, QClipboard::Clipboard);
    return true;
}

#endif
