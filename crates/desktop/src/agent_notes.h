#ifndef LINXTERM_AGENT_NOTES_H
#define LINXTERM_AGENT_NOTES_H
#include <QBuffer>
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
// The picture an agent gets of a page: `shown` is all of what a person sees of it, `page` the page's own size.
// All of it is never enlarged, a part up to four times.
inline QJsonObject agent_notes_picture(const QImage& shown,const QSizeF& page,const QJsonObject& asked) {
    const auto refuse=[](const char* error){return QJsonObject{{"ok",false},{"error",QString::fromLatin1(error)}};};
    const auto notes=asked.value("notes").toObject();
    const auto region=agent_notes_region(notes,page);
    if(region.isEmpty())return refuse("The page is not showing in its window.");
    const double across=shown.width()/page.width(),down=shown.height()/page.height();
    const auto part=QRectF(region.x()*across,region.y()*down,region.width()*across,region.height()*down).toRect().intersected(shown.rect());
    if(part.isEmpty())return refuse("The page is not showing in its window.");
    const auto picture=shown.copy(part);
    double scale=qMin(region.size()==page?1.0:4.0,qMin(qBound(320,asked.value("max_width").toInt(1280),1920)/region.width(),qBound(200,asked.value("max_height").toInt(800),1200)/region.height()));
    // Base64 of this has to fit the 4 MiB message to the adapter, with room for the rest.
    for(int tries=0;tries<6;tries++,scale*=0.7) {
        auto scaled=picture.scaled(qMax(1,qRound(region.width()*scale)),qMax(1,qRound(region.height()*scale)),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
        agent_notes_draw(scaled,notes);
        QByteArray png;
        QBuffer buffer(&png);
        buffer.open(QIODevice::WriteOnly);
        if(!scaled.save(&buffer,"PNG"))return refuse("The screenshot could not be encoded.");
        if(png.size()>2'800'000)continue;
        return {{"ok",true},{"image_data",QString::fromLatin1(png.toBase64())},{"image_width",scaled.width()},{"image_height",scaled.height()}};
    }
    return refuse("The screenshot is too large to send.");
}
#endif
