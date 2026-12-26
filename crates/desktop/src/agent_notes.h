#ifndef LINXTERM_AGENT_NOTES_H
#define LINXTERM_AGENT_NOTES_H
#include <QByteArray>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRectF>
#include <cstddef>
// The agent's pointer, a grid and numbers on a picture for it: drawn by linxterm_core::agent_picture,
// as on VNC pictures. See agent_notes.rs.
extern "C" bool linxterm_agent_notes(unsigned char* pixels,size_t width,size_t height,size_t stride,const unsigned char* notes,size_t notes_len);
inline void agent_notes_draw(QImage& image,const QJsonObject& notes) {
    if(notes.isEmpty() || image.isNull())return;
    if(image.format()!=QImage::Format_RGB32)image=image.convertToFormat(QImage::Format_RGB32);
    const auto json=QJsonDocument(notes).toJson(QJsonDocument::Compact);
    linxterm_agent_notes(image.bits(),size_t(image.width()),size_t(image.height()),size_t(image.bytesPerLine()),reinterpret_cast<const unsigned char*>(json.constData()),size_t(json.size()));
}
// The part of a page or desktop a picture is to show, or all of it.
inline QRectF agent_notes_region(const QJsonObject& notes,const QSizeF& whole) {
    const auto r=notes.value("region").toObject();
    const QRectF part(r.value("x").toDouble(),r.value("y").toDouble(),r.value("width").toDouble(),r.value("height").toDouble());
    const auto kept=part.intersected(QRectF(QPointF(0,0),whole));
    return kept.isEmpty()?QRectF(QPointF(0,0),whole):kept;
}
#endif
