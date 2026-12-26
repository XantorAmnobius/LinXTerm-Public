#ifndef LINXTERM_SHIPPING_SCENE_H
#define LINXTERM_SHIPPING_SCENE_H

#include "shipping_art.h"
#include <QVariantMap>

class ShippingScene {
public:
    static constexpr double duration() { return 24.; }
    static constexpr double stillTime() { return 18.9; }
    bool empty() const { return source.isNull(); }
    bool hasToolbar() const { return !empty() && realBar; }

    void prepare(const QImage &picture,const QVariantMap &layout,QSize window) {
        using namespace shipping_art;
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1110.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        title=layout.value("title").toString();
        punchline=layout.value("punchline").toString();
        front=cartonFront(title);
        mark=impression();
        output=QImage(source.size(),QImage::Format_RGB32);
        wall=QImage(source.size(),QImage::Format_RGB32);
        QPainter p(&wall);
        setView(p);
        warehouse(p,w,h);
        p.end();
        splitWindow(layout,window);
    }

    const QImage &frame(double t) {
        using namespace shipping_art;
        if(empty() || t<=.12 || t>=23.85)return source;
        QPainter p(&output);
        p.drawImage(0,0,t<1.32?source:wall);
        setView(p);
        if(t<1.32){
            opening(p,t);
            return output;
        }
        belt(p,w,t);
        const double offset=(w*.5+520)*(ease(1.76,3.25,t)+ease(20.82,22.48,t)-1);
        const double shut=ease(5.42,6.51,t);
        const double shock=impact(t,8.62)+impact(t,11.06)+1.5*impact(t,13.61)+impact(t,16.42);
        // Front and rear walls straddle the captured window as it folds.
        p.save();
        p.translate(offset,0);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(3,9,19,127));
        p.drawEllipse(QRectF(-377,643,754,62));
        p.translate(0,681);
        p.scale(1+.027*shock,1-.046*shock);
        p.translate(0,-681);
        cartonBack(p,shut);
        const double left=spring(t,7.06,8.62)+spring(t,11.52,13.61);
        const double right=spring(t,9.06,11.06);
        flap(p,-1,shut-.69*left);
        flap(p,1,shut-.71*right);
        p.restore();
        if(t<5.52)windowSheet(p,t);
        const Beam b=toolbarPose(t,left,right);
        if(t<14)toolbar(p,b,t);
        p.save();
        p.translate(offset,0);
        p.save();
        p.translate(0,681);
        p.scale(1+.027*shock,1-.046*shock);
        p.translate(0,-681);
        cartonNear(p,shut,front);
        tape(p,t);
        if(t>20.19)looseEnd(p,t);
        p.restore();
        if(t>3.28)worker(p,b,t);
        for(double at:{7.06,9.06,11.52}){
            double side=at==9.06?1:-1;
            pop(p,{side*b.width*.5,b.y+side*b.rise},t,at+.07,side);
        }
        for(int side:{-1,1})pop(p,{side*269.,370},t,13.61,side);
        stamp(p,t,mark);
        p.restore();
        if(t<2.06)opening(p,t);
        if(t>17.06 && t<21.25)ticket(p,t);
        if(t>21.65){
            // The next sheet on the belt is the complete, original window.
            double u=ease(21.65,23.85,t);
            double width=608+(w-608)*u,height=330+(h-330)*u;
            double x=-width*.5-(1-u)*(w*.5+340);
            QRectF rect(x,405-height/2+100*(1-u),width,height);
            plate(p,rect.adjusted(-6,-6,6,6),paper,5);
            p.drawImage(rect,source);
        }
        return output;
    }

private:
    struct Beam {
        double width,height,y,rise;
        double surface(double x) const {return y+2*x/width*rise-height*.5;}
    };
    QImage source,wall,front,mark,sheet,bar,output;
    QString title,punchline;
    double w=0,h=0,scale=1,barTop=0,barHeight=0;
    bool realBar=false;

    void setView(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(w*.5,(h-810)*.5);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        p.setRenderHint(QPainter::Antialiasing);
    }

    void splitWindow(const QVariantMap &layout,QSize window) {
        // Only crop our in-memory Qt frame. Preserve the actual height and
        // both ends of the toolbar. Collapse unused space between tool groups.
        const int sw=source.width(),sh=source.height();
        const double sx=sw/double(std::max(1,window.width())),sy=sh/double(std::max(1,window.height()));
        int top=qRound(layout.value("top").toDouble()*sy);
        int rows=qRound(layout.value("height").toDouble()*sy);
        realBar=top>=0 && rows>1 && top+rows<sh;
        if(!realBar){top=0;rows=std::max(1,sh/16);}
        barTop=(810-h)*.5+top/scale;
        barHeight=rows/scale;
        sheet=QImage(sw,std::max(1,sh-rows),QImage::Format_RGB32);
        QPainter page(&sheet);
        if(top>0)page.drawImage(0,0,source,0,0,sw,top);
        if(sh>top+rows)page.drawImage(0,top,source,0,top+rows,sw,sh-top-rows);
        page.end();
        const auto boxes=layout.value("icons").toList();
        int cut=0,gap=0,last=0;
        for(int i=0;realBar && i+3<boxes.size();i+=4){
            double x=boxes[i].toDouble();
            int start=std::clamp(qRound((x-26)*sx),0,sw);
            if(last && start-last>gap){cut=last;gap=start-last;}
            last=std::clamp(qRound((x+boxes[i+2].toDouble()+26)*sx),0,sw);
        }
        if(gap<sw/6 || gap>=sw)gap=0;
        bar=QImage(sw-gap,rows,QImage::Format_RGB32);
        QPainter strip(&bar);
        if(cut>0)strip.drawImage(0,0,source,0,top,cut,rows);
        strip.drawImage(cut,0,source,cut+gap,top,sw-cut-gap,rows);
    }

    // Compression on impact and a damped overshoot on the first rebound.
    static double impact(double t,double at) {
        const double s=t-at;
        return s<0?0:std::sin(s*25)*std::exp(-s*8);
    }
    static double spring(double t,double at,double end) {
        if(t<at || t>=end)return 0;
        const double s=t-at;
        double r=1-std::cos(13*s)*std::exp(-6*s);
        return r*(1-bug_art::ease(end-.4,end,t));
    }
    static double jump(double t,double start,double end) {
        double a=std::clamp((t-start)/(end-start),0.,1.);
        return 4*a*(1-a);
    }

    void opening(QPainter &p,double t) const {
        using namespace shipping_art;
        p.save();
        double u=ease(.12,.48,t)*(1-ease(1.34,2.06,t));
        p.translate(0,352+55*(1-u));
        p.scale(u,u);
        plate(p,{-300,-64,600,142},QColor(0,0,0,105),24);
        plate(p,{-298,-74,596,140},ink,21);
        plate(p,{-292,-68,584,128},paper,16);
        face(p,{{172,49},{250,48},{226,98}},paper);
        bug_art::label(p,{-255,-60,510,38},19,QColor(129,70,27),"LINXTERM  /  IT SUPPORT");
        lettering(p,{-278,-33,556,86},title+"!",53,ink);
        p.restore();
    }

    void windowSheet(QPainter &p,double t) const {
        using namespace shipping_art;
        const double u=ease(1.32,3.16,t),fold=ease(3.12,4.89,t),fall=ease(4.57,5.46,t);
        const double width=w+(588-w)*u-99*fold;
        const double height=(h-barHeight)*(1-u)+301*u-215*fold;
        const double top=(405-h/2+barHeight)*(1-u)+124*u+100*fold+207*fall;
        // Accordion pleats. Each strip preserves its pixels with a different
        // projected depth and alternating light on the facing paper folds.
        const double x=-width*.5;
        for(int i=0;i<8;i++){
            double y=top+i*height/8;
            double dx=(i%2?-1:1)*fold*21;
            p.save();
            p.translate(x+dx,y);
            p.shear(-16*dx/height,0);
            QRectF dest(0,0,width,height/8+.6);
            p.drawImage(dest,sheet,QRectF(0,i*sheet.height()/8.,sheet.width(),sheet.height()/8.));
            if(fold>0){
                p.fillRect(dest,i%2?QColor(6,20,45,int(fold*100)):QColor(255,236,187,int(fold*34)));
                line(p,QColor(77,52,48,int(fold*175)),2);
                p.drawLine(dest.topLeft(),dest.topRight());
            }
            p.restore();
        }
    }

    Beam toolbarPose(double t,double left,double right) const {
        using bug_art::ease;
        const double u=ease(1.32,3.16,t);
        const double push=ease(5.13,6.49,t),seal=ease(13.24,13.66,t);
        const double close=push*(1-std::max(left,right));
        return {w+(683-w)*u-127*close,barHeight+(49-barHeight)*u,
                (barTop+.5*barHeight)*(1-u)+82*u+261*push-73*(left+right)+60*seal,
                82*(left-right)};
    }

    void toolbar(QPainter &p,const Beam &b,double t) const {
        using namespace shipping_art;
        p.save();
        p.translate(0,b.y);
        p.shear(0,2*b.rise/b.width);
        QRectF r(-b.width/2,-b.height/2,b.width,b.height);
        double u=ease(1.32,2.87,t);
        if(u>0){
            plate(p,r.adjusted(-7,-6,7,12),ink,8);
            plate(p,r.adjusted(-4,-4,4,6),QColor(99,206,213),5);
        }
        if(u<1){
            QRectF src(0,(barTop-405+h/2)*scale,source.width(),barHeight*scale);
            p.drawImage(r,source,src);
        }
        if(u>0){
            p.setOpacity(u);
            p.drawImage(r,bar);
        }
        p.restore();
    }

    // Just as the parcel leaves, the tape lifts at one end.
    void looseEnd(QPainter &p,double t) const {
        using namespace shipping_art;
        double up=spring(t,20.19,24.);
        p.save();
        p.setClipRect(QRectF(-500,120,427,238));
        p.translate(-113,396);
        p.rotate(30*up);
        plate(p,{-240,-24,284,56},ink,6);
        plate(p,{-237,-21,279,49},QColor(99,206,213),4);
        p.drawImage(QRectF(-233,-17,275,41),bar,QRectF(0,0,bar.width()*.4,bar.height()));
        p.restore();
        face(p,{{-167,359},{-89,335-23*up},{-58,340},{-72,357},{-67,370}},
             QColor(255,192,72),QColor(186,122,33));
        pop(p,{-300,278},t,20.32,-1);
    }

    void worker(QPainter &p,const Beam &b,double t) const {
        using namespace shipping_art;
        double arrive=ease(3.28,4.28,t),press=ease(5.09,6.47,t);
        double chase=ease(7.08,8.39,t),run=ease(9.28,10.78,t);
        double stomp=ease(12.31,13.61,t),retreat=ease(14.45,15.52,t);
        const double lunge=ease(20.64,21.59,t);
        double x=369+(w*.5-270)*(1-arrive)-401*press-192*chase+445*run-221*stomp+198*retreat-363*lunge;
        double air=jump(t,5.09,6.47)+jump(t,7.2,8.62)+jump(t,9.45,11.06)+
                   jump(t,12.31,13.61)+jump(t,14.45,15.52)+jump(t,16.42,17.13)+jump(t,20.64,21.59);
        double y=335+46*(1-arrive)-118*jump(t,3.28,4.28);
        y+=(b.surface(x)-y)*press;
        y=std::min(y,348.);
        // Follow a ballistic arc between take-off and landing, independently
        // of the toolbar moving underneath the airborne beetle.
        auto leap=[&](double start,double end,double from,double to,double height){
            if(t>=start && t<=end)y=from+(to-from)*(t-start)/(end-start)-height*air;
        };
        leap(5.09,6.47,335,318,123);
        leap(7.2,8.62,228,318,72);
        leap(9.45,11.06,298,318,110);
        leap(12.31,13.61,298,348,135);
        leap(14.45,15.52,348,348,142);
        leap(16.42,17.13,348,348,74);
        leap(20.64,21.59,348,318,121);
        if(t>21.59)y=318;
        const double strain=std::max({jump(t,6.43,7.07),jump(t,8.56,9.08),
                                      jump(t,11.01,11.53),jump(t,13.55,14.44)});
        const double size=(.45+.41*arrive)*(1-.09*air);
        p.save();
        p.translate(x,y-4+3*std::sin(15*t));
        p.scale(size,size);
        p.rotate((1-air)*std::atan(2*b.rise/b.width)*57.296+air*(t<9?-12:13)
                 +strain*6*std::sin(t*47)+2*std::sin(5*t));
        const int look=t<8.6?-1:t<11.22?1:t<14.43?-1:t<15.52?1:t<19.2||t>20.22?-1:0;
        porter(p,t,look,strain,air,air>.65||strain>.55);
        p.restore();
    }

    void ticket(QPainter &p,double t) const {
        using namespace shipping_art;
        const double u=ease(17.06,17.55,t)*(1-ease(20.71,21.25,t));
        p.save();
        p.translate(0,92-204*(1-u));
        plate(p,{-372,-62,744,137},ink,20);
        plate(p,{-366,-57,732,125},paper,15);
        face(p,{{156,58},{215,58},{197,92}},paper);
        int split=punchline.indexOf(' ',punchline.size()/2);
        if(split<0)split=int(punchline.size());
        lettering(p,{-347,-51,694,56},punchline.left(split),34,ink);
        lettering(p,{-347,0,694,54},punchline.mid(split+1),32,QColor(157,50,29));
        p.restore();
    }
};
#endif
