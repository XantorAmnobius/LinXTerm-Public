#ifndef LINXTERM_VNC_DISPLAY_H
#define LINXTERM_VNC_DISPLAY_H
#include <QImage>
#include <QQmlApplicationEngine>
#include <QQuickImageProvider>
#include <QString>
#include <cstddef>

// The picture lives in Rust, and this asks for it by tab. Sizes go first, because it can change.
extern "C" int linxterm_vnc_frame_size(const char* id, std::size_t length, int* width, int* height);
extern "C" int linxterm_vnc_frame_copy(const char* id, std::size_t length, unsigned char* out, std::size_t capacity, int width, int height);

class LinxtermVncImages final:public QQuickImageProvider {
public:
    LinxtermVncImages():QQuickImageProvider(QQuickImageProvider::Image) {}
    QImage requestImage(const QString& id,QSize* size,const QSize&) override {
        // The serial after the slash only makes each new picture a new address.
        const QByteArray tab=id.section(QLatin1Char('/'),0,0).toUtf8();
        int width=0,height=0;
        if(!linxterm_vnc_frame_size(tab.constData(),static_cast<std::size_t>(tab.size()),&width,&height)||width<=0||height<=0)
            return QImage();
        QImage image(width,height,QImage::Format_RGB32);
        if(image.isNull()||!linxterm_vnc_frame_copy(tab.constData(),static_cast<std::size_t>(tab.size()),image.bits(),static_cast<std::size_t>(image.sizeInBytes()),width,height))
            return QImage();
        if(size)*size=image.size();
        return image;
    }
};

inline void initialize_vnc_images(QQmlApplicationEngine& engine) {
    engine.addImageProvider(QStringLiteral("vnc"),new LinxtermVncImages());
}
#endif
