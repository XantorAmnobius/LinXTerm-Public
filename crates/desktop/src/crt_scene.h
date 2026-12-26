#ifndef LINXTERM_CRT_SCENE_H
#define LINXTERM_CRT_SCENE_H

#include "dialup_desk.h"

// Both scenes use the same glass, scan lines and shutdown sequence. The desk,
// barrel distortion, phosphor and reflection are prepared once per showing.
class CrtScene {
public:
    bool empty() const { return source.isNull(); }
    double duration() const { return 19.; }
    double stillTime() const { return modem ? 15. : 4.; }

    void prepare(const QImage &picture, bool dial) {
        modem = dial;
        source = picture.convertToFormat(QImage::Format_RGB32);
        output = QImage(source.size(), QImage::Format_RGB32);
        room = QImage(source.size(), QImage::Format_RGB32);
        unit = std::min(source.width() / 1440., source.height() / 810.);
        desk.translate(source.width() * .5 - 720 * unit, source.height() - 810 * unit);
        desk.scale(unit,unit);
        cabinet();
        phosphor();
    }

    void touch(double x, double y, double t) {
        if (modem || t >= lineDrop) return;
        magnet = QPointF(x * source.width(),y * source.height()) - tube.topLeft();
        moved = t;
    }

    QString stage(double t) const {
        if (t >= off()) return "off";
        if (t >= lost) return "NO CARRIER";
        if (t >= lineDrop) return modem ? "pickup" : "interrupted";
        if (!modem) return "phosphor";
        if (t >= 7.5) return "connected";
        if (t >= 3.8) return "training";
        return "dialling";
    }

    const QImage &frame(double t) {
        if (t <= 0 || t >= duration() - .05) return source;
        QPainter p(&output);
        p.drawImage(0,0,room);
        raster(t);
        p.setRenderHint(QPainter::Antialiasing);
        p.save();
        p.translate(tube.topLeft());
        p.setClipPath(glass);
        p.fillRect(screen.rect(), QColor("#030808"));
        const double phase = t - off();
        if (phase < 0) {
            p.drawImage(0,0,screen);
        } else {
            // Vertical deflection fails first, then the horizontal scan and
            // finally the hot spot in the centre of the tube decay.
            using namespace dialup;
            const double w = screen.width(), h = screen.height();
            const double height = std::max(1.,h * (1 - ease(0,.36,phase)));
            const double width = w * (1 - ease(.49,.94,phase));
            const double energy = ease(.03,.31,phase) * (1 - ease(.82,1.38,phase));
            p.setOpacity(1 - ease(.25,.44,phase));
            if (phase < .44) p.drawImage(QRectF(0,(h-height)/2,w,height),screen);
            p.setOpacity(energy);
            glow(p,w/2,h/2,width*.72+unit*30,23*unit,QColor("#53fab3"));
            p.fillRect(QRectF((w-width)/2,h/2-1.4*unit,width,2.8*unit),Qt::white);
            glow(p,w/2,h/2,28*unit,28*unit,Qt::white);
            p.setOpacity(1);
        }
        p.drawImage(0,0,reflection);
        p.restore();
        p.save();
        p.setTransform(desk);
        dialup::led(p,power.x(),power.y(),phase<0,"#60ee59");
        if (modem) {
            dialup::indicators(p,t);
            dialup::handset(p,t,source.width() / (2 * unit) - 720);
        }
        p.restore();
        p.setOpacity(1 - dialup::ease(0,.44,t) * (1 - dialup::ease(1.42,2.1,phase)));
        p.drawImage(0,0,source);
        return output;
    }

private:
    QImage source, room, screen, picture, reflection, output;
    QRect tube;
    QPainterPath glass;
    QTransform desk;
    QPointF power, magnet;
    double unit = 1, moved = -10;
    bool modem = false;
    static constexpr double lineDrop = 13., lost = 13.53;
    double off() const { return duration() - 2.15; }

    void cabinet() {
        using namespace dialup;
        QPainter p(&room);
        p.setRenderHint(QPainter::Antialiasing);
        const double w=room.width(), h=room.height();
        p.fillRect(room.rect(),finish(0,h,"#101625","#3c576a"));
        p.setTransform(desk);
        const double top = 810 - h/unit;
        const double left = 720 - w/unit/2;
        if (modem) {
            glow(p,720,435,960,800,QColor("#729daa"));
            p.fillRect(QRectF(left,547,w/unit,263),finish(547,263,"#463135","#896147"));
            for (int i=0; i<230; ++i) {
                const double x=std::fmod(i*877.,w/unit+300);
                const double y=548 + std::fmod(i*41.7,262.);
                p.fillRect(QRectF(left+x-300,y,310+90*std::sin(i),1.3),QColor(28,14,28,22));
            }
            glow(p,710,605,750,72,QColor(0,0,0,225));
            box(p,{403,570,630,51},16,finish(570,51,"#100f13","#60574c"));
            // The telephone line runs behind the front panel.
            QPainterPath cable;
            cable.moveTo(808,703);
            cable.cubicTo(932,690,871,535,1011,688);
            p.setBrush(Qt::NoBrush);
            p.setPen(QPen(QColor("#251d1d"),9));
            p.drawPath(cable);
        }
        const QRectF outer = modem ? QRectF(137,top+11,1166,580-top)
                                   : QRectF(left+9,top+9,w/unit-18,h/unit-18);
        const QRectF window = outer.adjusted(48,33,-48,-61);
        const double chin=outer.bottom()-32;
        const auto front = modem ? finish(top,580-top,"#f4edda","#a79c87")
                                 : finish(top,810-top,"#42494d","#21272a");
        box(p,outer.translated(0,8),30,QColor("#151515"));
        box(p,outer,30,front,modem ? "#706c63" : "#0d1213",2);
        box(p,outer.adjusted(5,5,-5,-6),26,Qt::NoBrush,QColor(255,246,223,53),2);
        box(p,window.adjusted(-19,-15,19,15),33,
            finish(window.y(),window.height(),modem?"#766d5c":"#090d10",modem?"#efead5":"#545b5c"));
        box(p,window.adjusted(-7,-7,7,7),31,QColor("#080d10"));
        const QColor lettering=modem ? "#383730" : "#d0d4c8";
        label(p,{outer.left()+48,chin-10,118,26},"LinXTerm",19,lettering);
        for (int i=0; i<22; ++i)
            box(p,{outer.left()+198+i*6,chin-5,3,18},1.5,modem ? QColor("#696258") : QColor("#0f1216"));
        const double right = outer.right() - (modem ? 320 : 0);
        for (int i=0;i<4;++i)
            box(p,{right-283+i*36,chin-3,26,12},3,finish(chin-3,12,"#747879","#181a1a"));
        box(p,{right-106,chin-9,49,25},6,finish(chin-9,25,"#626669","#202528"),"#121718");
        power = {right-124,chin+3};
        tube=desk.mapRect(window).toAlignedRect();
        if (modem) {
            modemCase(p);
            telephone(p);
        }
    }

    void phosphor() {
        using namespace dialup;
        const int w=tube.width(), h=tube.height();
        screen=QImage(tube.size(),QImage::Format_RGB32);
        picture=QImage(tube.size(),QImage::Format_RGB32);
        reflection=QImage(tube.size(),QImage::Format_ARGB32_Premultiplied);
        reflection.fill(Qt::transparent);
        const double a=w*.023, b=h*.042;
        glass.moveTo(2*a,b);
        glass.quadTo(w*.5,-b*.7,w-2*a,b);
        glass.quadTo(w-a,b,w-a,2*b);
        glass.quadTo(w+a*.78,h*.5,w-a,h-2*b);
        glass.quadTo(w-a,h-b,w-2*a,h-b);
        glass.quadTo(w*.5,h+b*.7,2*a,h-b);
        glass.quadTo(a,h-b,a,h-2*b);
        glass.quadTo(-.78*a,h*.5,a,2*b);
        glass.quadTo(a,b,2*a,b);
        QPainter coating(&reflection);
        glow(coating,.27*w,0,.54*w,.39*h,QColor(206,240,255,34));
        QRadialGradient shade(.5,.5,.69);
        shade.setCoordinateMode(QGradient::ObjectBoundingMode);
        shade.setColorAt(0,Qt::transparent);
        shade.setColorAt(.55,QColor(0,4,8,10));
        shade.setColorAt(1,QColor(0,2,6,154));
        coating.fillRect(screen.rect(),shade);
        coating.setPen(QPen(QColor(0,0,0,62),1));
        for (int y=1;y<h;y+=3) coating.drawLine(0,y,w,y);
        coating.setPen(QPen(QColor(210,240,250,43),2));
        coating.drawPath(glass);

        // Lay out the entire window inside the bowed screen. Transform light
        // panels to dark phosphor without inverting the dark terminal panes.
        const auto image=source.scaled(tube.size(),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
        for (int y=0;y<h;++y) {
            auto *dest=reinterpret_cast<QRgb*>(picture.scanLine(y));
            const double v=2.*y/h-1;
            for (int x=0;x<w;++x) {
                const double u=2.*x/w-1;
                const int sy=std::clamp(qRound((.5+.5*v*(1.018+.09*u*u))*h),0,h-1);
                const int sx=std::clamp(qRound((.5+.5*u*(1.013+.05*v*v))*w),0,w-1);
                const auto *line=reinterpret_cast<const QRgb*>(image.constScanLine(sy));
                const QRgb sample=line[sx];
                if (modem) {
                    dest[x]=qRgb(qRed(sample)*.78+8,qGreen(sample)*.85+12,qBlue(sample)*.85+10);
                } else {
                    const int lum=qGray(sample);
                    const int echo=qGray(line[std::max(0,sx-4)]);
                    const int edge=std::abs(lum-qGray(line[std::max(0,sx-1)]));
                    const int beam=std::min(255,13+int(1.6*std::min(lum,255-lum))+edge*2+std::abs(lum-echo)/2);
                    dest[x]=qRgb(beam*beam/475,beam,beam*.56);
                }
            }
        }
        if (!modem) {
            // Diffuse the phosphor through the glass without blurring the type.
            const auto glowMap=picture.scaled(std::max(1,w/7),std::max(1,h/7),
                                              Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
            QPainter bloom(&picture);
            bloom.setCompositionMode(QPainter::CompositionMode_Screen);
            bloom.setRenderHint(QPainter::SmoothPixmapTransform);
            bloom.setOpacity(.43);
            bloom.drawImage(picture.rect(),glowMap);
        }
    }

    void raster(double t) {
        using namespace dialup;
        const int w=screen.width(),h=screen.height();
        QPainter p(&screen);
        p.fillRect(screen.rect(),QColor("#031310"));
        if (modem) dial(p,t);
        else if (t < lost) {
            const double surge=1-ease(.03,.55,std::abs(t-6.7));
            // Keep the green picture while the dial tone and handshake play.
            // At the click, lose horizontal sync and let the phosphor die away.
            const double drop=ease(lineDrop,lineDrop+.07,t);
            p.setOpacity(1-.85*ease(lineDrop,lost,t));
            const double field=1-ease(.1,1.1,t-moved);
            for (int y=0;y<h;++y) {
                const double row=double(y)/h;
                const double roll=std::fmod(t*.31,1.3)-.14;
                const double crest=1-ease(0,.095,std::abs(row-roll));
                const double radius=(y-magnet.y())/(h*.1);
                const double bend=std::sin(17*t+row*34)*crest*5 + surge*std::sin(8.*y+t*44)*13
                                  + field*std::sin(radius*3+t*5)*38/(1+radius*radius);
                const double tear=drop*w*.13*std::sin(61*t+std::floor(y/7.)*31);
                p.drawImage(QPoint(qRound(unit*bend+tear),y),picture,QRect(0,y,w,1));
            }
            p.setOpacity(.12);
            p.drawImage(QPoint(5+qRound(surge*10),1),picture);
            p.setOpacity(1);
            if (field>0) glow(p,magnet.x(),magnet.y(),h*.21,h*.24,QColor(55,255,151,int(76*field)));
            if (surge>0) snow(p,t,surge);
            if (drop>0) snow(p,t,drop);
        } else if (t<15.) {
            p.setOpacity(.15*(1-ease(lost,15.,t)));
            p.drawImage(0,0,picture);
            p.setOpacity(1);
        }
        if (t>=lost) {
            const double scale=std::min(w/1000.,h/460.);
            p.save();
            p.translate(w*.5,h*.5);
            p.scale(scale,scale);
            glow(p,-15,0,464,187,QColor(0,255,143,30));
            label(p,{-450,-95,880,131},"NO CARRIER",102,"#adffd0",true);
            if (int(t*3)%2==0) p.fillRect(QRectF(-309,55,24,35),QColor("#82ffc0"));
            p.restore();
        }
        // A slow sweep of the electron beam and a faint fluctuation in light.
        const double band=h*(std::fmod(.31*t,1.3)-.14);
        QLinearGradient sweep(0,band-h*.13,0,band+h*.13);
        sweep.setColorAt(0,Qt::transparent);
        sweep.setColorAt(.5,QColor(100,255,171,24));
        sweep.setColorAt(1,Qt::transparent);
        p.fillRect(screen.rect(),sweep);
        p.fillRect(screen.rect(),QColor(0,0,0,8+int(5*std::sin(23*t))));
    }

    void snow(QPainter &p, double t, double intensity) const {
        quint32 seed=quint32(t*30)+1;
        for (int i=0;i<1100;++i) {
            seed=seed*1664525u+1013904223u;
            const int x=int(seed%screen.width());
            seed=seed*1664525u+1013904223u;
            const int y=int(seed%screen.height());
            p.fillRect(QRect(x,y,1+int(seed%65),1),QColor(219,255,223,int(intensity*125)));
        }
    }

    void dial(QPainter &p, double t) const {
        using namespace dialup;
        const double w=screen.width(),h=screen.height();
        // The receiving end draws strips of the real picture and stalls at 56%.
        const int progress=std::clamp(int((t-7.5)*10.4),0,56);
        if (t>=7.5) {
            const int bottom=qRound(h*progress/100.);
            if (t<lost) {
                p.drawImage(QPoint(0,0),picture,QRect(0,0,int(w),bottom));
                if (t<lineDrop) p.fillRect(QRectF(0,bottom,w,3),QColor("#bbffdc"));
                else {
                    for (int y=0;y<bottom;y+=6) {
                        const int shift=qRound(w*.16*std::sin(y*37.+t*92.));
                        p.drawImage(QPoint(shift,y),picture,QRect(0,y,int(w),6));
                    }
                    snow(p,t,1);
                }
            } else {
                p.setOpacity(.14*(1-ease(lost,15,t)));
                p.drawImage(QPoint(0,0),picture,QRect(0,0,int(w),bottom));
                p.setOpacity(1);
            }
        }
        p.save();
        const double scale=std::min(w/1000.,h/460.);
        p.translate(w/2,h/2);
        p.scale(scale,scale);
        p.translate(-500,-230);
        const QColor green("#82ffc0");
        const int start=Qt::AlignLeft|Qt::AlignVCenter;
        if (t<7.5) {
            label(p,{63,32,890,47},"LinXTerm   /   Personal Communications",28,green,true,start);
            p.fillRect(QRectF(64,86,869,2),QColor("#286a51"));
            const auto line=[&](double y,QString text) {
                label(p,{64,y,860,49},text,30,green,true,start);
            };
            line(108,"ATZ");
            if (t>.43) line(153,"OK");
            if (t>.85) {
                const int n=std::clamp(int((t-1.25)/.15)+1,0,7);
                line(198,"ATDT "+QString("5550142").left(n));
            }
            if (t>=2.4) line(255,t<3.8 ? "RINGING..." : "NEGOTIATING...");
            if (t>=3.8) {
                for (int i=0;i<84;++i) {
                    const double half=3+17*std::abs(std::sin(17*t+i*.34)+.8*std::cos(12*t+i));
                    p.fillRect(QRectF(65.+i*10,360-half,6,2*half),green);
                }
            }
        } else if (t<lineDrop) {
            label(p,{65,289,860,52},"CONNECT 56000",32,green,true,start);
            label(p,{65,345,850,37},QString("Receiving window   %1%").arg(progress),24,green,true,start);
            box(p,{65,394,860,20},2,Qt::NoBrush,green);
            for (int i=0;i<progress;++i)
                p.fillRect(QRectF(69.+i*8.5,398,6.8,12),green);
        }
        p.restore();
    }
};

#endif
