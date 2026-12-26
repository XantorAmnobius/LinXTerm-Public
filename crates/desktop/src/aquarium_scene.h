#ifndef LINXTERM_AQUARIUM_SCENE_H
#define LINXTERM_AQUARIUM_SCENE_H

#include "aquarium_art.h"
#include <QVariantMap>

// Calm computer. Only the dry and wet pictures of this Qt window and the
// small toolbar cutouts are retained. No control is ever moved or hidden.
class AquariumScene {
public:
    bool empty() const { return source.isNull(); }
    double duration() const { return 26.; }
    double stillTime() const { return 18.; }
    double lastCurrent() const { return moved; }
    int iconCount() const { return icons.size(); }

    void prepare(const QImage &picture, const QVariantMap &layout, QSize window) {
        source = picture.convertToFormat(QImage::Format_RGB32);
        output = QImage(source.size(),QImage::Format_RGB32);
        wet = QImage(source.size(),QImage::Format_RGB32);
        unit = std::min({std::sqrt(source.width()*source.height()/(1440.*810.)),
                         source.width()/670.,source.height()/430.});
        w = source.width()/unit;
        h = source.height()/unit;
        floorY = layout.value("status",window.height()).toDouble()*h/window.height();
        const auto boxes = layout.value("icons").toList();
        for (int i=0;i+3<boxes.size();i+=4) {
            const double sx = double(source.width())/window.width();
            const double sy = double(source.height())/window.height();
            QRect box = QRectF(boxes[i].toDouble()*sx,boxes[i+1].toDouble()*sy,
                               boxes[i+2].toDouble()*sx,boxes[i+3].toDouble()*sy).toAlignedRect();
            if (!source.rect().contains(box) || box.width()<4 || box.height()<4) continue;
            QImage image = source.copy(box).convertToFormat(QImage::Format_ARGB32_Premultiplied);
            auto bg = image.pixel(0,0);
            for (int y=0;y<image.height();++y) {
                QRgb *line = reinterpret_cast<QRgb *>(image.scanLine(y));
                for (int x=0;x<image.width();++x) {
                    QRgb c = line[x];
                    if (std::abs(qRed(bg)-qRed(c))+std::abs(qGreen(bg)-qGreen(c))
                            +std::abs(qBlue(bg)-qBlue(c)) < 40) line[x] = 0;
                }
            }
            icons.push_back({box,image});
        }
        // Keep the original window recognisable in light and dark themes.
        for (int y=0;y<source.height();++y) {
            auto in = reinterpret_cast<const QRgb *>(source.constScanLine(y));
            auto out = reinterpret_cast<QRgb *>(wet.scanLine(y));
            double light = 1.-double(y)/source.height();
            for (int x=0;x<source.width();++x) {
                QRgb c = in[x];
                int l = qGray(c);
                out[x] = qRgb(3+int(.082*qRed(c)*light),
                              26+int(69*light+(.13+.22*light)*l+.066*qGreen(c)),
                              56+int(70*light+(.17+.11*light)*l+.08*qBlue(c)));
            }
        }
        cleared = wet;
        QPainter erase(&cleared);
        for(const auto &icon:icons) {
            QColor bg = wet.pixelColor(icon.box.topLeft());
            erase.fillRect(icon.box,bg);
        }
        makeLight();
    }

    void touch(double x, double y, double t) {
        if (y*h<surface(x*w,t)) return;
        if(t-moved>.18) started=t;
        pointer = QPointF(x*w,y*h);
        moved = t;
    }

    const QImage &frame(double t) {
        using namespace aquarium;
        if(t<=0 || t>=25.85) return source;
        QPainter p(&output);
        p.drawImage(0,0,source);
        p.scale(unit,unit);
        p.setRenderHint(QPainter::Antialiasing);
        QPainterPath line;
        line.moveTo(0,surface(0,t));
        for(double x=5; x<w; x+=5) line.lineTo(x,surface(x,t));
        line.lineTo(w,surface(w,t));
        QPainterPath water = line;
        water.lineTo(w,h); water.lineTo(0,h); water.closeSubpath();
        p.save();
        if (level(t)>-12) p.setClipPath(water);
        refraction(p,t);
        sunlight(p,t);
        shoal(p,t);
        p.setOpacity(ease(.8,3.3,t)*(1-ease(22.5,24.6,t)));
        garden(p,w,h,t);
        p.setOpacity(1.);
        life(p,t);
        floatingTools(p,t);
        bubbles(p,t);
        p.restore();
        if (level(t)<h+12 && level(t)>-18) {
            p.setPen(QPen(QColor(28,206,243,83),15));
            p.drawPath(line);
            p.setPen(QPen(QColor(132,255,253,165),6));
            p.drawPath(line);
            p.setPen(QPen(QColor(244,255,250,230),2));
            p.drawPath(line);
            for (int i=0;i<75;i++) {
                double x = seed(970+i)*w+12*std::sin(t*2+i);
                double y = surface(x,t)+2+seed(317+i)*6;
                p.drawLine(QPointF(x,y),QPointF(x+seed(i)*8,y));
            }
        }
        // The snorkel can break the waterline during the descent.
        if (t>13.6 && t<24.8) {
            double u = (t-13.6)/11.2;
            double x = -105+(w+210)*u;
            double dive = h*(.45+.068*std::sin(7*u)) + 13*std::sin(3.7*t);
            double rise = ease(19.65,21.25,t);
            double y = dive*(1-rise) + (surface(x,t)+17)*rise;
            p.translate(x,y);
            p.scale(1.18,1.18);
            snorkeller(p,t);
            for(int i=0;i<4;i++) {
                double age = std::fmod(t*.87+i*.25,1.);
                if (y-94-age*118>surface(x+72,t))
                    bubble(p,{70-70*age+std::sin(11*age)*7,-79-100*age},6*(1-age));
            }
        }
        return output;
    }

private:
    struct Icon { QRect box; QImage image; };
    QImage source, wet, cleared, output, caustics;
    QVector<Icon> icons;
    QVector<quint8> tile;
    double w=0,h=0,unit=1,floorY=0,started=-10,moved=-10;
    QPointF pointer;

    double level(double t) const {
        using aquarium::ease;
        return h+22-(h+56)*ease(0,6.55,t)*(1-ease(19.9,25.8,t));
    }
    double surface(double x, double t) const {
        return level(t)+6*std::sin(x*.017+t*2.3)+3.7*std::sin(x*.038-t*3.9)
                  +1.2*std::sin(x*.079+t*5.6);
    }
    double surge(double t) const {
        return aquarium::ease(0,.22,t-started)*(1-aquarium::ease(.14,1.65,t-moved));
    }

    // A seamless tile of highlights where neighbouring wavelets meet.
    // Warp its two axes independently each frame on a low-resolution grid.
    void makeLight() {
        using aquarium::seed;
        caustics = QImage(std::max(1,source.width()/4),std::max(1,source.height()/4),
                          QImage::Format_ARGB32_Premultiplied);
        tile.resize(256*256);
        for(int y=0;y<256;y++) {
            for(int x=0;x<256;x++) {
                double first=1e5,second=1e5;
                for (int j=y/32-1;j<=y/32+1;j++) {
                    for (int i=x/32-1;i<=x/32+1;i++) {
                        int cell = (i&7)+8*(j&7);
                        double dx = x-(i*32+5+22*seed(cell)), dy = y-(j*32+5+22*seed(cell+76));
                        double d = dx*dx+dy*dy;
                        if (d<first) {second=first;first=d;}
                        else if (d<second) second=d;
                    }
                }
                double gap = std::sqrt(second)-std::sqrt(first);
                tile[y*256+x] = quint8(160/(1+.82*gap*gap)+55/(1+.04*gap*gap));
            }
        }
    }

    void sunlight(QPainter &p, double t) {
        const double top = std::max(-35.,level(t));
        double amplitude = surge(t);
        const int nx=caustics.width(), ny=caustics.height();
        QVector<double> bend(nx);
        for(int x=0;x<nx;x++)
            bend[x]=6*std::sin(x*.084+t*1.25)+3.5*std::sin(x*.145-t);
        for(int y=0;y<ny;++y) {
            double depth = (y*h/ny-top)/h;
            double shift = 10*std::sin(y*.165+t)+5*std::sin(y*.39-1.24*t);
            double band = .09+.24*std::pow(std::abs(depth-.45)*1.6,2)
                          +.36*std::exp(-std::abs(depth)*10);
            auto row = reinterpret_cast<QRgb *>(caustics.scanLine(y));
            for(int x=0;x<nx;++x) {
                int ix = int(x*.95+shift+4*t)&255;
                int iy = int(y*1.76+bend[x]+3*t)&255;
                int a = int(tile[ix+iy*256]*band);
                row[x]=qRgba(a/2,a,a,a);
            }
        }
        p.setRenderHint(QPainter::SmoothPixmapTransform,true);
        p.drawImage(QRectF(0,0,w,h),caustics);
        // Moving shafts of sunlight fan out below the surface.
        p.save();
        p.translate(w*.32+std::sin(t*.5)*35,top);
        p.shear(-.28,0);
        for(int j=0;j<13;j++) {
            double x = (aquarium::seed(372+j)-.28)*w*1.3;
            double r = 18+aquarium::seed(194+j)*86;
            QLinearGradient beam(0,0,0,h*.93);
            beam.setColorAt(0,QColor(183,255,246,18+int(10*std::sin(t*1.17+j))));
            beam.setColorAt(1,QColor(76,227,250,0));
            p.setPen(Qt::NoPen);
            p.setBrush(beam);
            double end=x*1.27+38*std::sin(t*.69+j);
            p.drawPolygon(QPolygonF{{x-r*.25,-25},{x+r*.25,-25},{end+r,h},{end-r,h}});
        }
        p.restore();
        QLinearGradient tint(0,top,0,top+std::min(270.,h*.47));
        tint.setColorAt(0,QColor(128,255,240,139));
        tint.setColorAt(.23,QColor(22,232,234,68));
        tint.setColorAt(1,QColor(12,179,255,0));
        p.fillRect(QRectF(0,0,w,h),tint);
        if (amplitude>0) {
            p.setBrush(Qt::NoBrush);
            for(int j=0;j<3;j++) {
                double r = 26+43*j+95*(t-moved);
                p.setPen(QPen(QColor(185,255,255,int(92*amplitude)),2));
                p.drawEllipse(pointer,r,r*.54);
            }
        }
    }

    void refraction(QPainter &p, double t) const {
        double top = level(t);
        const auto &glass = t>=6 && t<=20 ? cleared : wet;
        p.save();
        p.resetTransform();
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        // Refract narrow bands in screen pixels. The two-pixel overscan
        // keeps the original dry picture from leaking at the frame edges.
        int dy = std::max(1,qRound(2*unit));
        for (int y=std::max(0,int((top-14)*unit));y<source.height();y+=dy) {
            double v = y/unit;
            double crest = std::exp(-std::abs(v-top)*.024);
            double shift = (2+8*crest)*(std::sin(.049*v+2*t)+.52*std::sin(.113*v-3*t));
            double offset = (1.5+3*crest)*std::sin(.083*v+t*2.34);
            double sy = std::clamp(y+unit*offset,0.,double(source.height()-dy));
            double margin = std::ceil(std::abs(shift)*unit)+2;
            p.drawImage(QRectF(shift*unit-margin,y,source.width()+2*margin,dy),
                        glass,QRectF(0,sy,source.width(),dy));
        }
        p.restore();
    }

    void floatingTools(QPainter &p, double t) const {
        using namespace aquarium;
        if (t<6 || t>20) return;
        for (int i=0;i<icons.size();++i) {
            const auto &icon = icons[i];
            double lag = .83*seed(i+15);
            double f = ease(6+lag,8.9+lag,t)*(1-ease(17.6+lag,19.95,t));
            auto home = QRectF(icon.box).center()/unit;
            double x = 25+(.5+i)*(w-50)/icons.size()+12*std::sin(i+t*.97);
            double y = (.081+.16*seed(17+i))*h+20*std::sin(1.41*t+i);
            // The incoming current first pulls the icons down, then their
            // bubbles float up and spread across the top of the tank.
            y += h*.17*(1-ease(9,13,t));
            double radius = std::clamp(.39*w/icons.size(),18.,29.);
            double size = icon.box.width()/unit*(1-f) + 1.12*radius*f;
            p.save();
            p.translate(home+(QPointF(x,y)-home)*f);
            p.rotate(14*f*std::sin(1.7*t+i));
            if (f>.05) bubble(p,{},f*radius);
            p.drawImage(QRectF(-size/2,-size/2,size,size),icon.image);
            p.restore();
        }
    }

    void shoal(QPainter &p, double t) const {
        p.setPen(Qt::NoPen);
        for (int i=0;i<31;++i) {
            const double x = std::fmod(87*t+520*aquarium::seed(i),w+125)-62;
            const double y = h*(.3+.28*aquarium::seed(i+45)) + 33*std::sin(t+x/175);
            if (y<surface(x,t)+18) continue;
            p.save();
            p.translate(x,y);
            double z = .45+.67*aquarium::seed(i+179);
            p.scale(z,z);
            p.setBrush(QColor(9,55,105,94));
            p.drawEllipse(QPointF(),16,4.5);
            p.drawPolygon(QPolygonF{{-11,0},{-22,-6},{-22,6}});
            p.setPen(QPen(QColor(134,249,255,124),1.2));
            p.drawLine(-10,-2,9,-2);
            p.restore();
        }
    }

    void life(QPainter &p, double t) const {
        using namespace aquarium;
        // Reef fish enter and leave through the sides. Their swimming
        // depth tracks the waterline as the tank fills and empties.
        struct Track {double start, seconds, y, scale; int dir, kind;};
        static constexpr Track paths[] = {
            {1.76,11.8,.77,.78,1,2},{2.3,12.6,.68,.62,1,0},
            {2.8,13.2,.59,.99,-1,1},{4.24,12.2,.32,1.12,1,3},
            {5.7,15.6,.84,.68,-1,2},{6.9,13.6,.46,1.36,-1,0},
            {10.5,13.3,.76,1.15,1,1},{12.6,12.1,.33,.83,-1,2},
            {14.3,10.4,.61,.66,1,3},{15.2,9.5,.67,.6,1,3},
            {17.6,7.1,.81,.86,-1,0}
        };
        int index=0;
        for (const auto &path:paths) {
            int i=index++;
            double u = (t-path.start)/path.seconds;
            if (u<=0 || u>=1) continue;
            double x = (path.dir==1 ? u : 1-u)*(w+244)-122;
            double top = surface(x,t);
            double y = std::max(top+49*path.scale,h*path.y+33*std::sin(x*.009+t*1.3+i));
            QPointF away = QPointF(x,y)-pointer;
            double range = std::hypot(away.x(),away.y());
            double react = surge(t)*(1-ease(30,285,range));
            QPointF drift = away*(react*124/std::max(1.,range));
            double z = path.scale*ease(6,137,h-top);
            if (z<=.01) continue;
            p.save();
            p.translate(x+drift.x(),std::clamp(y+drift.y(),top+34*z,h+90.));
            p.scale(path.dir*z,z);
            p.rotate(5*std::cos(t*1.3+i)+react*drift.y()*.16);
            fish(p,path.kind,t*(5.5+react*3)+i);
            p.restore();
        }
        if (t>2 && t<24.1) {
            p.save();
            double f = ease(2,23.7,t);
            p.translate(-80+(w+160)*f+9*std::sin(t*3),floorY);
            crab(p,t);
            p.restore();
        }
    }

    void bubbles(QPainter &p,double t) const {
        using namespace aquarium;
        p.setPen(Qt::NoPen);
        for(int i=0;i<148;i++) {
            double f = std::fmod(seed(448+i)+t*(.039+.068*seed(i)),1.);
            double x = seed(160+i)*w+10*std::sin(t+i), y = (1-f)*h;
            p.setBrush(QColor(204,255,244,36+int(seed(i+24)*99)));
            double r = .5+1.42*seed(i+508);
            p.drawEllipse(QPointF(x,y),r,r);
        }
        for(int i=0;i<54;i++) {
            double f = std::fmod(t*(.1+.085*seed(i+5))+seed(i+86),1.);
            double x = seed(371+i/9)*w+18*std::sin(t*1.5+f*26+i)+34*f;
            double y = (1-f)*h;
            if(y>surface(x,t)+5)
                bubble(p,{x,y},(2+9*seed(i+59))*(.56+.7*f));
        }
    }
};
#endif
