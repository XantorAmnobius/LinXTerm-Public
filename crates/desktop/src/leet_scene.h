#ifndef LINXTERM_LEET_SCENE_H
#define LINXTERM_LEET_SCENE_H

#include "leet_art.h"
#include <QVariantMap>

// A single captured Qt frame, a precomputed green version and one back
// buffer. The pointer and the undo sweep reveal the unmodified first frame.
class LeetScene {
public:
    static constexpr double duration() { return 22.; }
    static constexpr double stillTime() { return 13.7; }
    bool empty() const { return original.isNull(); }
    double lastDecode() const { return moved; }
    int labelCount() const { return labels; }

    void prepare(const QImage &picture,const QVariantMap &layout,QSize window) {
        original=picture.convertToFormat(QImage::Format_RGB32);
        w=original.width();
        h=original.height();
        scale=std::min(w/1440.,h/810.);
        green=QImage(original.size(),QImage::Format_RGB32);
        output=QImage(original.size(),QImage::Format_RGB32);
        encode(layout,window);
        traces.clear();
        moved=-10;
        // Staggered tracks from all four edges, with lit solder pads.
        for(int i=0;i<84;i++){
            using bug_art::seed;
            const bool vertical=i%4>=2;
            const double length=(80+seed(i+70)*335)*scale;
            const double sign=i%2?1:-1;
            const double bend=(i%7<3?-1:1)*(15+seed(i+600)*68)*scale;
            const double start=(i/4+seed(i)*.8+.1)/21.*(vertical?w:h);
            auto point=[&](double distance,double offset){
                double x=(sign>0?0:(vertical?h:w))+sign*distance;
                return vertical ? QPointF(start+offset,x) : QPointF(x,start+offset);
            };
            QPainterPath track;
            track.moveTo(point(0,0));
            track.lineTo(point(.34*length,0));
            track.lineTo(point(.34*length+std::abs(bend),bend));
            track.lineTo(point(length,bend));
            traces.append(track);
        }
    }

    void touch(double x,double y,double t) {
        if(t>=15.25)return;
        lens=QPointF(x*w,y*h);
        moved=t;
    }

    const QImage &frame(double t) {
        using bug_art::ease;
        if(t<.26 || t>=21.74 || empty())return original;
        const bool undo=t>=15.65;
        const double coverage=undo?1-ease(15.65,18.32,t):ease(.26,5.35,t);
        const int front=int((h+150*scale)*coverage-75*scale);
        QPainter p(&output);
        p.setRenderHint(QPainter::Antialiasing);
        if(front<h)p.drawImage(0,0,original);
        if(front>0) {
            p.save();
            p.setClipRect(0,0,w,front);
            p.drawImage(0,0,green);
            circuitry(p,t);
            const double dim=ease(7.53,8.84,t)*.47;
            if(dim>0)p.fillRect(output.rect(),QColor(0,6,18,int(dim*255)));
            const double glitch=std::max(0.,sin(5.9*t)-.91)*10+(t>15.24&&t<15.95?1.6:0);
            if(glitch>0) {
                for(int i=0;i<14;i++){
                    int n=int(t*18)*16+i;
                    int y=int(h*bug_art::seed(n));
                    int dx=int((bug_art::seed(n+404)-.5)*68*glitch*scale);
                    p.drawImage(dx,y,green,0,y,w,std::max(1,int(scale*(i%5+1))));
                }
            }
            if(t-moved<1.3 && t>=moved)decode(p,t-moved);
            p.restore();
        }
        if(front>-74*scale && front<h+74*scale)beam(p,front,undo);
        if(t>7.65) {
            p.save();
            const double zoom=std::min(w/770.,h/804.);
            p.translate(w*.5,(h-740*zoom)*.55);
            p.scale(zoom,zoom);
            leet_art::typist(p,t,h/zoom);
            p.restore();
        }
        return output;
    }

private:
    QImage original,green,output;
    int w=0,h=0,labels=0;
    double scale=1,moved=-10;
    QPointF lens;
    QList<QPainterPath> traces;

    // Retain UI shapes, edges and icons in green phosphor. A patch of
    // small contrasting marks gets synthetic glyphs, with no OCR or access
    // to the underlying terminal, session labels or editable text.
    void encode(const QVariantMap &layout,QSize window) {
        for(int y=0;y<h;y++) {
            const auto *src=reinterpret_cast<const QRgb*>(original.constScanLine(y));
            const auto *prev=reinterpret_cast<const QRgb*>(original.constScanLine(std::max(0,y-1)));
            auto *dst=reinterpret_cast<QRgb*>(green.scanLine(y));
            for(int x=0;x<w;x++){
                int value=qGray(src[x]);
                int edge=std::max(std::abs(value-qGray(prev[x])),std::abs(value-qGray(src[std::max(0,x-1)])));
                int k=std::min(225,int(.76*edge)+(255-std::abs(value*2-255))/4);
                dst[x]=qRgb(2+k/5,17+k+value/25,20+k*2/3+value/45);
            }
        }
        const double sx=w/double(std::max(1,window.width())), sy=h/double(std::max(1,window.height()));
        const auto boxes=layout.value("boxes").toList(), words=layout.value("words").toList();
        const auto icons=layout.value("icons").toList();
        auto area=[&](const QVariantList &items,int i){
            return QRectF(items[i].toDouble()*sx,items[i+1].toDouble()*sy,
                          items[i+2].toDouble()*sx,items[i+3].toDouble()*sy);
        };
        QRegion reserved;
        for(const auto *items:{&boxes,&icons})
            for(int i=0;i+3<items->size();i+=4)
                reserved+=area(*items,i).toAlignedRect();
        QPainter p(&green);
        const int cw=std::max(6,int(8*std::min(sx,sy))),ch=cw*2;
        QFont mono=QFontDatabase::systemFont(QFontDatabase::FixedFont);
        mono.setBold(true);
        mono.setPixelSize(ch-1);
        p.setFont(mono);
        const QString glyphs="013457891337<>/{}";
        for(int y=0;y<h;y+=ch){
            for(int x=0;x<w;x+=cw){
                int busy=0;
                for(int j=y;j<std::min(h,y+ch);j++){
                    auto *row=reinterpret_cast<const QRgb*>(original.constScanLine(j));
                    int changes=0;
                    for(int i=x+1;i<std::min(w,x+cw);i++)
                        changes+=std::abs(qGray(row[i])-qGray(row[i-1]))>38;
                    busy+=changes>=2;
                }
                if(busy<std::max(2,ch/6))continue;
                const double v=bug_art::seed(x+y*31);
                QRect cell(x,y,cw,ch);
                if(reserved.intersects(cell))continue;
                p.fillRect(cell,QColor(2,24,25));
                p.setPen(QColor(43,int(148+v*106),123));
                p.drawText(cell,Qt::AlignCenter,glyphs.mid(int(v*glyphs.size())%glyphs.size(),1));
            }
        }
        // App captions use their real geometry and the shared Rust mapping.
        labels=0;
        for(int i=0;i<words.size() && i*4+3<boxes.size();i++) {
            const QRectF box=area(boxes,i*4);
            if(box.isEmpty() || !box.intersects(QRectF(green.rect())))continue;
            p.fillRect(box.adjusted(-1,0,1,0),QColor(2,24,25));
            bug_art::label(p,box,std::max(6,int(box.height()*.87)),QColor(134,255,178),words[i].toString());
            labels++;
        }
    }

    void circuitry(QPainter &p,double t) const {
        using namespace leet_art;
        const QColor mint(65,255,158);
        const int step=std::max(3,int(4*scale));
        p.setPen(QColor(0,0,9,42));
        for(int y=0;y<h;y+=step)p.drawLine(0,y,w,y);
        for(int i=0;i<traces.size();i++){
            const auto &path=traces[i];
            line(p,QColor(28,226,123,54+i%4*15),std::max(.65,scale));
            p.drawPath(path);
            const auto pad=path.currentPosition();
            p.drawEllipse(pad,3*scale,3*scale);
            double u=std::fmod(t*(.29+.22*bug_art::seed(i))+bug_art::seed(i+53)*3,2.);
            if(u<1){
                auto dot=path.pointAtPercent(u);
                glow(p,dot,11*scale,QColor(22,255,129,119));
                p.setBrush(mint);
                p.drawEllipse(dot,1.8*scale,1.8*scale);
            }
        }
        // A large echo of the small menu captions, with a scanning cursor.
        p.save();
        const double s=std::min(w/1220.,h/720.);
        p.translate(w*.194,h*.29);
        p.scale(s,s);
        p.setOpacity(1-.86*ease(7.45,8.5,t));
        glow(p,{98,95},283,QColor(14,234,97,45));
        p.fillRect(QRectF(-12,-13,288,201),QColor(2,20,25,198));
        line(p,mint,2);
        p.drawLine(-12,9,-12,-13);
        p.drawLine(-12,-13,25,-13);
        p.drawLine(276,164,276,188);
        p.drawLine(276,188,242,188);
        label(p,{2,0,250,24},16,QColor(67,209,151),"[ 11nX73rm  //  m0d3 ]");
        label(p,{-2,17,260,111},109,QColor(121,255,159),"1337");
        const QStringList words={"73rm1n41","53771n95","535510n5","70015"};
        int index=int(t*1.24)%words.size();
        label(p,{5,130,245,37},26,mint,"> "+words[index]+(int(t*4)%2?"_":" "));
        p.restore();
    }

    void beam(QPainter &p,double y,bool undo) const {
        QColor color=undo?QColor(255,172,65):QColor(38,255,117);
        QLinearGradient light(0,y-74*scale,0,y+74*scale);
        color.setAlpha(0);
        light.setColorAt(0,color);
        light.setColorAt(1,color);
        color.setAlpha(54);
        light.setColorAt(.34,color);
        light.setColorAt(.66,color);
        color.setAlpha(218);
        light.setColorAt(.5,color);
        p.fillRect(QRectF(0,y-74*scale,w,148*scale),light);
        leet_art::line(p,QColor(233,255,218),std::max(1.,2*scale));
        p.drawLine(QPointF(0,y),QPointF(w,y));
        for(int i=0;i<165;i++){
            double x=w*bug_art::seed(i+67);
            double age=std::fmod(std::abs(y)*.011+bug_art::seed(i+535),1.);
            double top=y+age*scale*(undo?1:-1)*(18+83*bug_art::seed(i));
            color.setAlpha(int(239*(1-age)));
            p.fillRect(QRectF(x,top,2*scale,scale*(2+i%11)),color);
        }
    }

    void decode(QPainter &p,double age) const {
        using namespace leet_art;
        double r=scale*123*(1-ease(.55,1.3,age));
        if(r<1)return;
        QPainterPath path;
        path.addEllipse(lens,r,r);
        p.save();
        p.setClipPath(path,Qt::IntersectClip);
        p.drawImage(0,0,original);
        p.restore();
        line(p,QColor(46,255,157),2*scale);
        p.drawPath(path);
        line(p,QColor(195,255,225),3*scale);
        p.save();
        p.translate(lens);
        p.rotate(age*40);
        for(int i=0;i<4;i++){
            p.drawArc(QRectF(-r-6,-r-6,r*2+12,r*2+12),-20*16,40*16);
            p.rotate(90);
        }
        p.restore();
    }
};
#endif
