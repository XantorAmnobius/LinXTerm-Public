#ifndef LINXTERM_SPACE_SCENE_H
#define LINXTERM_SPACE_SCENE_H

#include "space_art.h"

// 42. Invert the spiral into our own window picture until individual
// pieces tear free. The star flight, answer and spacewalk are drawn
// independently of the window, which is never changed by the calculation.
class SpaceScene {
public:
    bool empty() const { return source.isNull(); }
    double duration() const { return 26.; }
    double stillTime() const { return 21.38; }

    void prepare(const QImage &picture) {
        source = picture.convertToFormat(QImage::Format_RGB32);
        output = QImage(source.size(),QImage::Format_RGB32);
        scale = std::min(source.width()/1152.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        makeSky();
        makeDisc();
        makeDigits();
        prepareSpiral();
    }

    const QImage &frame(double t) {
        using namespace space_art;
        if(t<=0 || t>=25.84) return source;
        const QPointF centre(w/2,h/2);
        QPainter p(&output);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        if(t<1.15) {
            double shake = ease(0,1.14,t);
            p.drawImage(QRectF(-4+3*shake*std::sin(83*t),-4+3*shake*std::sin(61*t),
                               output.width()+8,output.height()+8),source);
        } else {
            double zoom = 1.+.19*ease(6,12.5,t);
            p.drawImage(QRectF((1-zoom)*output.width()/2,(1-zoom)*output.height()/2,
                               output.width()*zoom,output.height()*zoom),sky);
            p.save();
            p.scale(scale,scale);
            p.translate(centre);
            stars(p,t);
            p.restore();
            if(t<7.25) {
                // No active painter while accessing the target's scanlines.
                p.end();
                spiral(t);
                p.begin(&output);
            }
        }
        p.scale(scale,scale);
        p.translate(centre);
        p.setRenderHint(QPainter::Antialiasing);
        if (t<1.84) calculate(p,t);
        if (t>1.13 && t<8.42) {
            fragments(p,t);
            singularity(p,t);
        }
        if (t>7.1 && t<11.3) {
            double fly = ease(8.18,11.3,t);
            p.save();
            p.setOpacity(ease(7.1,8.34,t)*(1-ease(10.4,11.3,t)));
            planet(p,{-w*(.21+.6*fly),-h*(.17+.43*fly)},75+195*fly,true);
            planet(p,{w*(.27+.53*fly),h*(.21+.39*fly)},47+140*fly,false);
            p.restore();
        }
        if (t>12.65 && t<23.65) {
            p.save();
            p.translate(0,-h*.2);
            answer(p,t);
            p.restore();
            if (t>16.5) {
                p.save();
                double deck=std::min(h*.32,465.);
                p.translate(0,deck);
                accident(p,t,h*.5-deck);
                p.restore();
            }
        }
        if(t>=22.1) restore(p,t);
        return output;
    }

private:
    QImage source,output,sky,disc,numerals;
    double w=0,h=0,scale=1;
    struct Chip {QRect home; double radius,angle,at,end;};
    struct Spin {double c,s;};
    QVector<Chip> chips;
    QVector<quint16> radii;
    QVector<Spin> spins;
    int columns=0;
    QPainterPath digits;
    QVector<QPointF> constellation;

    static double cloud(double x, double y) {
        using namespace space_art;
        int ax=int(std::floor(x)), ay=int(std::floor(y));
        double u=ease(0,1,x-ax),v=ease(0,1,y-ay);
        int cell=ax+ay*397;
        return (1-v)*(seed(cell)*(1-u)+seed(cell+1)*u)
                  + v*(seed(cell+397)*(1-u)+seed(cell+398)*u);
    }
    void makeSky() {
        // Warped, overlapping octaves of noise form two dusty nebulae.
        sky=QImage(source.size()/2,QImage::Format_RGB32);
        for(int y=0;y<sky.height();++y) {
            auto row=reinterpret_cast<QRgb *>(sky.scanLine(y));
            for(int x=0;x<sky.width();++x) {
                double u=double(x)/sky.width(),v=double(y)/sky.height();
                double dx=u+cloud(u*4,v*4)*.22,dy=v+cloud(9+u*5,v*4)*.28;
                double dust=0;
                for(int k=0;k<6;++k) {
                    double f=6*(1<<k);
                    dust += (cloud(dx*f,dy*f)-.5)/(1+.67*k);
                }
                double d=(dy+.43*dx-.89)*3.6;
                double halo=std::exp(-d*d)*std::clamp(.53+dust,.02,1.4);
                double red=std::pow(std::sin(5*dx),2);
                double rim=.3+.7*std::min(1.,std::hypot(u-.5,v-.5)*2.5);
                double gas=halo*rim;
                row[x]=qRgb(int(4+gas*(13+116*red)),int(6+gas*(65-36*red)),int(23+gas*128));
            }
        }
    }

    void stars(QPainter &p,double t) const {
        using namespace space_art;
        const double drive=ease(8.35,12.39,t)*(1-ease(12.39,12.55,t));
        double elapsed=std::min(12.55,t);
        double advance=.016*elapsed+std::pow(std::max(0.,elapsed-8.35),3)*.033;
        for(int i=0;i<1420;++i) {
            const double z=1.055-std::fmod(seed(i+825)*1.1+advance,1.);
            double x=(seed(i+4001)-.5)*w/z, y=(seed(i+6401)-.5)*h/z;
            if(std::abs(x)>w*.5 || std::abs(y)>h*.5) continue;
            double size=(.38+seed(i+3494)*.99)/z;
            int light=int((.75+.25*std::sin(t*3+i))*std::min(255.,size*125));
            QColor c=i%7==0 ? QColor(255,205,137,light) : QColor(178+i%76,212+i%43,255,light);
            double streak=drive*(.2+.25*(1-z));
            if (streak>.01){
                p.setPen(QPen(c,std::min(2.8,size*.69)));
                p.drawLine(QPointF(x,y),QPointF(x*(1-streak),y*(1-streak)));
            } else {
                p.fillRect(QRectF(x,y,std::min(size,3.),std::min(size,3.)),c);
                if(i%37==0 && size>1.35) glint(p,{x,y},size*3,c);
            }
        }
        if (drive>0) {
            glow(p,{},w*.51*drive,h*.5*drive,QColor(60,128,255,103));
            glow(p,{},118*drive,105*drive,QColor(203,240,255,157));
        }
    }

    void calculate(QPainter &p,double t) const {
        using namespace space_art;
        p.save();
        p.setOpacity(ease(.02,.36,t)*(1-ease(1.05,1.84,t)));
        p.fillRect(QRectF(-w/2,-h/2,w,h),QColor(4,14,39,64));
        glow(p,{},261,126,QColor("#030826"));
        p.setPen(QPen(QColor("#63f4ff"),2));
        for(int k=0;k<4;k++) {
            double r=45+k*8+t*16;
            p.drawArc(QRectF(-r,-r,2*r,2*r),int((k*120+t*(k%2?-275:240))*16),115*16);
        }
        p.fillRect(-95,-17,190,34,QColor("#091535"));
        bug_art::label(p,{-92,-18,184,36},20,QColor("#aafaff"),QString("CALCULATING %1").arg(int(100*t)%100,2,10,QLatin1Char('0')));
        p.restore();
    }

    void prepareSpiral() {
        using namespace space_art;
        int width=source.width(),height=source.height();
        columns=(width+31)/32;
        for(int y=0;y<height;y+=16) {
            for(int x=0;x<width;x+=32) {
                QRect box(x,y,std::min(width-x,32),std::min(height-y,16));
                QPointF from=QRectF(box).center()-QPointF(width*.5,height*.5);
                double distance=std::hypot(from.x(),from.y())/scale;
                double at=3.2+1.1*std::sin(.022*from.y()+.01*from.x())+2.2*seed(chips.size()+4);
                chips.push_back({box,distance,std::atan2(from.y(),from.x()),at,
                                 std::min(7.16,at+1.4+seed(chips.size()+31)*1.56)});
            }
        }
        radii.resize(width*height);
        auto table=radii.data();
        for(int y=0;y<height;++y) {
            double dy=y+.5-height*.5;
            for(int x=0;x<width;++x) {
                double dx=x+.5-width*.5;
                table[y*width+x]=quint16(std::sqrt(dx*dx+dy*dy)*4);
            }
        }
        spins.resize(int(std::hypot(width,height)*2)+2);
    }

    static double shrink(double t) {return 1-.97*space_art::ease(1.8,7.34,t);}
    static double twist(double r,double t) {
        return 2.65*space_art::ease(1.15,6.58,t)/(.125+std::pow(r/590.,1.32));
    }

    // A quarter-pixel radial table makes the inverse mapping continuous
    // across panels. Match the forward flight of each released piece below.
    void spiral(double t) {
        double factor=shrink(t);
        auto rotation=spins.data();
        for(int i=0;i<spins.size();i++) {
            double a=twist(i/(4*scale*factor),t);
            rotation[i]={std::cos(a)/factor,std::sin(a)/factor};
        }
        const auto table=radii.constData();
        const auto panel=chips.constData();
        const auto in=reinterpret_cast<const QRgb *>(source.constBits());
        int width=source.width(),height=source.height(),stride=source.bytesPerLine()/4;
        for(int y=0;y<height;++y) {
            auto row=reinterpret_cast<QRgb *>(output.scanLine(y));
            double dy=y+.5-height*.5;
            for(int x=0;x<width;++x) {
                const auto &a=rotation[table[y*width+x]];
                double dx=x+.5-width*.5;
                int sx=int(dx*a.c+dy*a.s+width*.5), sy=int(dy*a.c-dx*a.s+height*.5);
                if(sx<0 || sy<0 || sx>=width || sy>=height) continue;
                if(t>=panel[(sy/16)*columns+sx/32].at)continue;
                row[x]=in[sy*stride+sx];
            }
        }
    }

    void fragments(QPainter &p,double t) const {
        using namespace space_art;
        if(t<2.1 || t>7.16)return;
        p.save();
        p.setRenderHint(QPainter::Antialiasing,false);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        for(const auto &part:chips) {
            if(t<part.at || t>=part.end)continue;
            double f=(t-part.at)/(part.end-part.at);
            double r=part.radius*shrink(t)*(1-f*f);
            if(r<60)continue;
            double a=part.angle+twist(part.radius,t)+f*f*5;
            double z=shrink(t)*(1-f)/scale;
            p.save();
            p.translate(r*std::cos(a),r*std::sin(a));
            p.rotate((a-part.angle)*360/turn);
            p.scale(z*(1+1.74*f),z*(1-.57*f));
            auto box=QRectF(part.home);
            box.moveCenter({});
            p.drawImage(box,source,part.home);
            p.fillRect(box,QColor(255,132,25,int(171*f)));
            p.restore();
        }
        p.restore();
    }

    void makeDisc() {
        using namespace space_art;
        disc=QImage(1040,600,QImage::Format_ARGB32_Premultiplied);
        disc.fill(Qt::transparent);
        QPainter p(&disc);
        p.setRenderHint(QPainter::Antialiasing);
        p.translate(520,300);
        glow(p,{},382,295,QColor(20,5,34,235));
        glow(p,{},514,106,QColor(255,89,28,220));
        // Circular photon ring and a thin disc seen almost edge-on.
        for(int j=0;j<2;j++){
            p.setBrush(Qt::NoBrush);
            if(j==1) {
                glow(p,{},157,157,QColor("#ff893a"));
                for(int k=0;k<7;k++){
                    p.setPen(QPen(QColor(255,135+k*18,55+k*20,50+k*28),18.-2.5*k));
                    p.drawEllipse(QPointF(),103,103);
                }
                p.setBrush(QColor("#01010a"));
                p.setPen(Qt::NoPen);
                p.drawEllipse(QPointF(),101,101);
                p.setBrush(Qt::NoBrush);
            }
            for(int i=0;i<126;i++) {
                double r=111+std::pow(seed(i),1.7)*292;
                double a=(j==0?0:180)+seed(i+903)*180;
                double ry=r*.202;
                p.setPen(QPen(QColor(255,87+int(152*seed(i+77)),60,int(55+112*seed(i+8))),1+seed(i+46)*4));
                p.drawArc(QRectF(-r,-ry,2*r,2*ry),int(a*16),int(std::min(54.,(1+j)*180-a)*16));
            }
            for(int i=0;i<6;i++){
                double r=139+i*4;
                p.setPen(QPen(QColor(255,214+i*7,155+i*15,179),2));
                p.drawArc(QRectF(-r,-r*.21,2*r,r*.42),180*j*16,180*16);
            }
        }
        glow(p,{-123,29},184,29,QColor("#ff9237"));
        glint(p,{-118,27},15,QColor("#fffddd"));
    }

    void singularity(QPainter &p,double t) const {
        using namespace space_art;
        double z=ease(1.13,3.16,t)*(1-ease(7.63,8.42,t));
        if (z<.005) return;
        p.save();
        p.scale(z,z);
        p.rotate(-14);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        p.drawImage(-520,-300,disc);
        // Hotter material on the inside overtakes the cooler outer disc.
        for(int i=0;i<240;i++) {
            double r=117+seed(i+232)*259;
            double a=seed(i+676)*turn+t*(635/r);
            double x=r*std::cos(a), y=.204*r*std::sin(a);
            if(y<0 && x*x+y*y<108*108) continue;
            double d=a-.036;
            p.setPen(QPen(QColor(255,220,140,int(215*(1-r/435))),1.4));
            p.drawLine(QPointF(x,y),QPointF(r*std::cos(d),.204*r*std::sin(d)));
        }
        p.restore();
    }

    void makeDigits() {
        // The shape is independent of installed fonts and DPI.
        using namespace space_art;
        digits.addPolygon(QPolygonF{{-96,-155},{-23,-155},{-23,43},{4,43},{4,92},
                                    {-23,92},{-23,155},{-83,155},{-83,92},{-243,92},{-243,42}});
        digits.closeSubpath();
        digits.addPolygon(QPolygonF{{-83,-74},{-83,43},{-174,43}});
        digits.closeSubpath();
        digits.moveTo(30,-75);
        digits.cubicTo(45,-189,238,-191,238,-73);
        digits.cubicTo(238,4,153,30,98,99);
        digits.lineTo(244,99);
        digits.lineTo(244,155);
        digits.lineTo(25,155);
        digits.lineTo(25,109);
        digits.cubicTo(61,38,175,-22,175,-71);
        digits.cubicTo(175,-119,101,-120,89,-61);
        digits.closeSubpath();
        for(int i=0;i<9900;i++) {
            QPointF point(496*seed(i+7)-248,318*seed(i+15390)-159);
            if(digits.contains(point)) constellation.push_back(point);
        }
        numerals=QImage(620,428,QImage::Format_ARGB32_Premultiplied);
        numerals.fill(Qt::transparent);
        QPainter p(&numerals);
        p.setRenderHint(QPainter::Antialiasing);
        p.translate(310,214);
        for(int i=22;i>0;--i) {
            p.setPen(QPen(QColor(255,154,40,1+int(25*std::exp(-.26*i))),3*i,
                           Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
            p.drawPath(digits);
        }
        p.fillPath(digits,QColor(249,138,36,104));
    }

    void answer(QPainter &p,double t) const {
        using namespace space_art;
        double lit=ease(14.5,16.6,t)*(1-ease(unplug,22.64,t));
        double spread=ease(unplug+.07,23.18,t);
        p.save();
        if(lit>0) {
            glow(p,{},420,279,QColor(98,107,255,int(129*lit)));
            p.setOpacity(lit);
            p.setRenderHint(QPainter::SmoothPixmapTransform);
            p.drawImage(-310,-214,numerals);
        }
        p.setPen(Qt::NoPen);
        p.setOpacity(ease(12.65,13.46,t)*(1-spread));
        const QColor ice("#9deaff"),light("#fff6cc"),amber("#ffbd49");
        for(int i=0;i<constellation.size();++i) {
            const double delay=.98*seed(i+9);
            double f=1-ease(12.75+delay,15.43+delay,t);
            double a=turn*seed(i+2300)+f*1.65;
            double r=(f+spread)*(.22+seed(i+6769))*w*.67;
            QPointF point=constellation[i]+QPointF(std::cos(a),std::sin(a))*r;
            double intensity=seed(i+271);
            double size=(.78+2.1*intensity)*(.85+.23*std::sin(4*t+i))*(1.-.64*f);
            QColor color=i%8==0 ? ice : i%3 ? light : amber;
            if(i%96==0) glint(p,point,size*4,color);
            else p.fillRect(QRectF(point,QSizeF(size,size)),color);
        }
        p.setOpacity(lit);
        bug_art::label(p,{-425,178,850,46},29,QColor("#eaf7ff"),"Answer calculated successfully.");
        p.setOpacity(lit*ease(16.85,17.26,t));
        bug_art::label(p,{-400,222,800,43},28,QColor("#ffd174"),"Original question lost.");
        p.restore();
    }

    void restore(QPainter &p,double t) const {
        using namespace space_art;
        // The plug cuts the galaxy's power. The picture grows back from
        // the last point of light, ending on the untouched original.
        double off=ease(unplug,23.55,t);
        if(off>0) p.fillRect(QRectF(-w/2,-h/2,w,h),QColor(1,2,10,int(255*off*.66)));
        double f=ease(23.67,25.82,t);
        double r=std::hypot(w,h)*.56*f;
        if(f>0) {
            p.save();
            QPainterPath opening;
            opening.addEllipse(QPointF(),r,r);
            p.setClipPath(opening,Qt::IntersectClip);
            p.drawImage(QRectF(-w/2,-h/2,w,h),source);
            p.restore();
            p.setPen(QPen(QColor(143,232,255,int((1-f)*233)),7));
            p.setBrush(Qt::NoBrush);
            p.drawEllipse(QPointF(),r,r);
        }
        double flash=ease(23.29,23.72,t)*(1-ease(23.72,24.43,t));
        if(flash>0) {
            glow(p,{},w*.57*flash,22*flash,QColor("#71daff"));
            glint(p,{},94*flash,QColor("#bfffff"));
        }
    }
};
#endif
