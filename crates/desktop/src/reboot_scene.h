#ifndef LINXTERM_REBOOT_SCENE_H
#define LINXTERM_REBOOT_SCENE_H

#include "reboot_art.h"

// The switch, power supply, cable and diagnostics are all drawings. The
// only input is a normalized pointer position for the flashlight.
class RebootScene {
public:
    static constexpr double duration() { return 26.; }
    static constexpr double stillTime() { return 23.15; }
    bool empty() const { return source.isNull(); }
    double lastMove() const { return moved; }

    void prepare(const QImage &picture) {
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1180.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        moved=-10;
        output=QImage(source.size(),QImage::Format_RGB32);
        workshop=QImage(source.size(),QImage::Format_RGB32);
        QPainter p(&workshop);
        view(p);
        reboot_art::backstage(p,w,h);
    }

    void touch(double x,double y,double t) {
        if(t<7 || t>=13.8)return;
        aim=QPointF((x-.5)*w,405+(y-.5)*h);
        moved=t;
    }

    const QImage &frame(double t) {
        using namespace reboot_art;
        if(empty() || t<=.03 || t>=25.86)return source;
        QPainter p(&output);
        if(t<5.48){
            intro(p,t);
        }else if(t<16.78){
            view(p);
            // Push in on the socket, then follow the recoil back to the floor.
            const double zoom=.49*reboot_art::ease(13.8,14.36,t);
            const double follow=reboot_art::ease(14.42,15.79,t);
            p.translate(zoom*(-265+510*follow),zoom*(-553+44*follow+214*reboot_art::arc(14.45,15.8,t)));
            p.scale(1+zoom,1+zoom);
            p.drawImage(bounds(),workshop);
            search(p,t);
        }else{
            p.fillRect(output.rect(),ink);
            view(p);
            restart(p,t);
        }
        return output;
    }

private:
    QImage source,workshop,output;
    double scale=1,w=0,h=0,moved=-10;
    QPointF aim;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(w*.5,(h-810)*.5);
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    QRectF bounds() const { return {-w/2,405-h/2,w,h}; }

    void intro(QPainter &p,double t) const {
        using namespace reboot_art;
        p.fillRect(output.rect(),Qt::black);
        view(p);
        const double down=ease(4.1,5.04,t);
        double width=w*(1-ease(4.95,5.39,t));
        double height=h*(1-down);
        if(height>1){
            QRectF panel(-width/2,405-height/2,width,height);
            p.drawImage(panel,source);
            p.fillRect(panel,QColor(5,10,25,int(103*ease(.01,.9,t)+96*down)));
        }
        if(down>.54){
            double glow=ease(.54,1,down)*(1-ease(5.19,5.47,t));
            plate(p,{-width/2,402,width,6},QColor(210,246,255,int(235*glow)),3);
            halo(p,{0,405},109,QColor(130,210,255,int(224*glow)));
            oval(p,{0,405},6,6,QColor(255,255,255,int(255*glow)));
        }
        if(t>=4.78)return;
        p.save();
        p.setOpacity(1-ease(4.22,4.78,t));
        const double pull=ease(.12,2.54,t),leap=ease(2.81,4.05,t);
        const double x=-(1-pull)*(w*.5+436)+3*std::sin(t*33)*(1-pull);
        const double press=ease(4.04,4.18,t);
        const double jump=arc(2.81,4.05,t);
        p.translate(x,0);
        oval(p,{0,579},281,70,QColor(0,0,0,70));
        p.save();
        p.translate(0,562);
        powerSwitch(p,press);
        p.restore();
        double bx=324*(1-leap),by=562-177*leap-210*jump+65*press;
        if(t<2.99){
            QPainterPath rope;
            rope.moveTo(183,531);
            rope.quadTo(211,521+85*ease(2.51,2.97,t),bx-71,by-57);
            line(p,ink,13);
            p.drawPath(rope);
            line(p,gold,7);
            p.drawPath(rope);
        }
        p.save();
        p.translate(bx,by);
        const double squash=arc(2.48,2.94,t)+arc(4.03,4.38,t);
        p.rotate(9*(1-pull)-jump*17);
        p.scale(1+.16*squash,1-.32*squash);
        technician(p,t,-1,std::sin(39*t),jump>.55||squash>.5,{-81,-56-45*jump},{69,-22-73*jump});
        p.restore();
        p.restore();
        if(t<3.24){
            p.save();
            p.translate(0,158-279*(1-ease(.07,.47,t)+ease(2.59,3.24,t)));
            plate(p,{-378,-89,756,177},ink,23);
            plate(p,{-371,-82,742,162},white,18);
            face(p,{{231,71},{292,70},{301,119}},white);
            label(p,{-306,-69,612,33},19,QColor(79,84,108),"LINXTERM  /  IT SUPPORT");
            lettering(p,{-350,-34,700,52},"Have you tried turning it",42,ink);
            lettering(p,{-350,12,700,56},"off and on again?",46,QColor(182,29,51));
            p.restore();
        }
    }

    // A soft pool of light searches without input. Mouse motion takes over
    // briefly, then releases it before the plug reaches the socket.
    QPointF lightAt(double t,QPointF feet,QPointF connector) const {
        using namespace reboot_art;
        auto a=feet+QPointF(49+63*std::sin(t*3),-62+53*std::cos(t*3));
        auto b=connector+QPointF(14,-22);
        double track=ease(8.42,10.02,t);
        auto centre=a+(b-a)*track;
        double hand=(1-ease(.69,1.49,t-moved))*(1-ease(12.79,13.65,t));
        return centre+(aim-centre)*hand;
    }

    void darkness(QPainter &p,QPointF at,double t) const {
        using namespace reboot_art;
        const double on=ease(7.04,7.48,t);
        const double live=ease(13.82,14.29,t);
        double radius=278+17*std::sin(3*t)+110*ease(10.16,12.91,t);
        QRadialGradient shade(at,radius);
        shade.setColorAt(0,QColor(6,8,24,3));
        shade.setColorAt(.59,QColor(5,8,25,16));
        shade.setColorAt(.8,QColor(5,8,25,77));
        shade.setColorAt(.85,QColor(4,7,24,104));
        shade.setColorAt(1,QColor(3,6,18,243));
        p.save();
        p.setOpacity(1-.74*live);
        plate(p,bounds(),shade);
        p.restore();
        if(on<1)p.fillRect(bounds(),QColor(2,4,12,int(255*(1-on))));
        if(on>0 && live<1){
            halo(p,at,radius,QColor(255,230,159,int(46*on*(1-live))));
            line(p,QColor(246,244,214,int(50*on*(1-live))),2);
            p.drawEllipse(at,radius*.815,radius*.815);
        }
        if(t>7.1 && t<10.94){
            p.save();
            p.setOpacity(ease(7.1,7.63,t)*(1-ease(10.23,10.94,t)));
            plate(p,{-264,86,528,55},QColor(11,26,47,225),26);
            lettering(p,{-253,85,506,54},"Move the mouse to aim the flashlight",23,white,false);
            p.restore();
        }
    }

    void search(QPainter &p,double t) const {
        using namespace reboot_art;
        double walk=ease(7.54,9.92,t);
        double lift=ease(9.96,10.88,t);
        double carry=ease(10.92,13.36,t);
        double push=ease(13.45,13.84,t);
        const double bounce=std::sin(18*t)*arc(10.92,13.36,t);
        QPointF connector(-108+260*carry+62*push,566-100*lift+4*bounce);
        QPointF feet(-348+112*walk+265*carry+46*push,595);
        const double shock=ease(13.82,13.99,t)*(1-ease(14.75,15.33,t));
        const double fly=arc(14.48,15.77,t);
        feet+=QPointF(-190*ease(14.48,15.77,t)+7*shock*std::sin(72*t),
                      -54*shock-184*fly+5*shock*std::cos(63*t));
        const auto centre=lightAt(t,feet,connector);
        plug(p,w,connector,t);
        if(t>=13.82){
            halo(p,{411,439},125,QColor(85,255,215,122));
            line(p,mint,7);
            p.drawPolyline(QPolygonF{{376,417},{396,437},{376,457}});
            p.drawLine(412,456,439,456);
            for(int i=0;i<6;i++)plate(p,{348.+i*20,508,11,11},mint,3);
        }
        oval(p,{feet.x(),597},102-26*fly,17-6*fly,QColor(1,7,25,107));
        const double bend=arc(9.62,10.94,t)+.5*arc(13.27,13.9,t)+arc(15.72,16.07,t);
        p.save();
        p.translate(feet);
        p.rotate(8*bend+9*shock*std::sin(t*45)-27*fly);
        p.scale(1+.11*bend,1-.19*bend);
        int look=t<6.16?-1:t<6.74?1:t<7.46?0:centre.x()<feet.x()?-1:1;
        double grip=ease(9.55,10.08,t)*(1-ease(13.96,14.53,t));
        QPointF hand(81,-45);
        hand+=(connector-feet+QPointF(-39,0)-hand)*grip;
        hand+=QPointF(0,-68*fly);
        technician(p,t,look,std::sin(32*t),shock>.1||fly>.2,{-83,-28-93*shock-48*fly},hand);
        p.restore();
        darkness(p,centre,t);
        if(t<7.48){
            p.save();
            p.setOpacity(ease(5.52,5.86,t)*(1-ease(7.04,7.48,t)));
            p.translate(feet);
            eyes(p,t,look,false);
            p.restore();
        }
        discharge(p,feet-QPointF(0,65),t);
        if(t>=16.15)p.fillRect(bounds(),QColor(9,15,34,int(255*ease(16.15,16.78,t))));
    }

    void diagnostics(QPainter &p,double t) const {
        using namespace reboot_art;
        p.save();
        p.setOpacity((1-ease(20.04,20.56,t))*ease(16.78,17.1,t));
        halo(p,{0,405},525,QColor(23,172,156,71));
        for(int y=0;y<810;y+=5)plate(p,{-w/2,double(y),w,1},QColor(112,201,215,11));
        label(p,{-465,122,930,73},46,mint,">_  LINXTERM  /  DIAGNOSTICS");
        const QStringList tests={"Power cable","Antennae detected","Common sense","Original problem"};
        const QStringList values={"CONNECTED","2 OF 2","SKIPPED","STILL THERE"};
        for(int i=0;i<4;i++){
            const double start=17.08+i*.62;
            if(t<start)continue;
            double y=253+i*73;
            label(p,{-438,y,487,52},31,white,tests[i]);
            label(p,{76,y,353,52},29,i>1?gold:mint,t>start+.26?values[i]:"...");
        }
        for(int i=0;i<34;i++)
            plate(p,{-402.+24*i,598,17,21},i<34*ease(16.88,19.92,t)?mint:QColor(38,64,84),2);
        p.restore();
    }

    void restart(QPainter &p,double t) const {
        using namespace reboot_art;
        const double boot=ease(19.97,21.06,t);
        const double exit=ease(24.99,25.86,t);
        if(boot>0){
            p.save();
            auto area=bounds();
            area.setHeight(h*boot);
            p.setClipRect(area);
            p.drawImage(bounds(),source);
            p.fillRect(area,QColor(3,11,30,int(184*(1-exit))));
            if(boot<1)plate(p,{-w/2,area.bottom()-6,w,6},mint);
            p.restore();
        }
        if(t<20.56)diagnostics(p,t);
        if(t<=20.54)return;
        p.save();
        double enter=ease(20.54,21.26,t);
        p.setOpacity(1-exit);
        p.translate(0,(h*.6+480)*(1-enter+exit));
        halo(p,{-288,382},376,QColor(35,198,186,121));
        p.save();
        p.translate(-345,605+5*std::sin(5*t));
        p.scale(2.05,2.05);
        technician(p,t,t<22.51?1:0,0,false,{-73,-29},{78,-23},ease(21.22,21.72,t));
        p.restore();
        p.translate(267,398);
        plate(p,{-261,-156,554,348},ink,23);
        plate(p,{-267,-167,552,345},white,22);
        face(p,{{-254,-102},{-329,-86},{-253,-66}},white);
        label(p,{-234,-145,486,37},21,QColor(63,85,109),"LINXTERM  /  IT SUPPORT");
        lettering(p,{-245,-108,508,76},"SYSTEM RESTORED",51,ink);
        if(t>=21.52)lettering(p,{-239,-21,498,55},"Original problem still exists.",31,QColor(148,53,36),false);
        if(t>=22.06){
            p.save();
            p.translate(8,100);
            double pop=ease(22.06,22.28,t)+.06*arc(22.18,22.47,t);
            p.scale(pop,pop);
            plate(p,{-253,-43,506,86},QColor(15,93,79),12);
            line(p,mint,6);
            p.drawPolyline(QPolygonF{{-228,0},{-216,11},{-196,-13}});
            lettering(p,{-186,-38,424,76},"Support ticket closed successfully.",25,white);
            p.restore();
        }
        p.restore();
    }
};
#endif
