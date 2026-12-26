#ifndef LINXTERM_FUBAR_SCENE_H
#define LINXTERM_FUBAR_SCENE_H

#include "fubar_art.h"
#include <QVariantMap>
#include <array>
#include <vector>

// All debris comes from one in-memory picture of LinXTerm. The modem,
// printer, log pages and falling glyphs are drawings with invented text.
class FubarScene {
public:
    static constexpr double duration(){return 46.;}
    static constexpr double stillTime(){return 24.69;}
    bool empty() const {return source.isNull();}
    double lastMove() const {return moved;}
    double stripHeight() const {return bar;}
    static double lift(double t){
        return bug_art::ease(36.95,38.04,t)*(1-bug_art::ease(40.63,41.24,t));
    }

    void prepare(const QImage &picture,const QVariantMap &layout){
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1320.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        bounds=QRectF(-w/2,405-h/2,w,h);
        moved=-10;
        gusts={};
        // Coordinates are normalized by the host before the picture is resized.
        auto pos=[&](const char *key){return std::clamp(layout.value(key).toDouble(),0.,1.);};
        double status=layout.value("bottom",1.).toDouble();
        bar=status>.55 && status<1 ? (1-status)*h:28.;
        floorY=bounds.bottom()-bar;
        double top=bounds.top();
        double menu=std::min(floorY,top+h*pos("menu"));
        double tools=std::clamp(top+h*pos("tools"),menu,floorY);
        double tabs=std::clamp(top+h*pos("tabs"),tools,floorY);
        double side=bounds.left()+w*pos("side");
        screwY=tools>top+12?tools-11:top+29;
        parts.clear();
        row(bounds.left(),w,top,menu,2,true);
        row(bounds.left(),w,menu,tools,3,true);
        row(bounds.left(),w,tools,tabs,5,false);
        for(int i=0;i<4;i++){
            double height=(floorY-tabs)/4;
            double y=tabs+height*i;
            row(bounds.left(),side-bounds.left(),y,y+height,1,false);
            row(side,bounds.right()-side,y,y+height,5,false);
        }
        for(int i=0;i<8;i++){
            ants[i]=fubar_art::worker(i);
            pages[i]=fubar_art::page(i);
        }
        output=QImage(source.size(),QImage::Format_RGB32);
        wall=QImage(source.size(),QImage::Format_RGB32);
        wall.fill(layer8_art::ink.rgb());
        QPainter p(&wall);
        view(p);
        fubar_art::workshop(p,bounds);
    }

    void touch(double x,double y,double t){
        if(t<15.1 || t>21.17)return;
        moved=t;
        if(t-gusts.back().at<.12)return;
        std::rotate(gusts.begin(),gusts.begin()+1,gusts.end());
        gusts.back()={bounds.topLeft()+QPointF(x*w,y*h),t};
    }

    const QImage &frame(double t){
        if(empty() || t<=.16 || t>=45.93)return source;
        bool wreck=t>6.3 && t<33.89;
        QPainter p(&output);
        p.drawImage(0,0,wreck?wall:source);
        view(p);
        if(t<=6.3)trigger(p,t);
        else if(wreck){
            panels(p,t);
            if(t<28.8)disaster(p,t);
            if(t>26.15)parade(p,t);
        }else finish(p,t);
        return output;
    }

private:
    struct Part { QRectF box; bool hanging; };
    struct Gust { QPointF atPoint; double at=-10; };
    QImage source,output,wall;
    QRectF bounds;
    std::vector<Part> parts;
    std::array<QImage,8> pages,ants;
    std::array<Gust,6> gusts;
    double w=0,h=0,scale=1,moved=-10,bar=0,floorY=0,screwY=0;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(-bounds.topLeft());
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    void row(double x,double width,double y,double end,int n,bool hanging){
        if(width<1 || end-y<1)return;
        for(int i=0;i<n;i++)parts.push_back({QRectF(x+i*width/n,y,width/n,end-y),hanging});
    }

    QRectF crop(QRectF box) const {
        return QRectF((box.topLeft()-bounds.topLeft())*scale,box.size()*scale);
    }

    void ant(QPainter &p,QPointF at,double size,double t,int n,bool reverse=false) const {
        p.save();
        p.translate(at);
        p.scale(reverse?-size:size,size);
        p.drawImage(QPointF(-52,-10),ants[(int(t*21)+n)%8]);
        p.restore();
    }

    void trigger(QPainter &p,double t) const;
    void panels(QPainter &p,double t) const;
    void disaster(QPainter &p,double t) const;
    void logs(QPainter &p,double t) const;
    void parade(QPainter &p,double t) const;
    void finish(QPainter &p,double t) const;
};

// Pick up from ID10T. Wait just long enough for the second button to
// appear harmless, then let the fastener fall from the actual toolbar.
inline void FubarScene::trigger(QPainter &p,double t) const {
    using namespace fubar_art;
    double enter=ease(.16,1.08,t)*(1-ease(2.91,3.84,t));
    if(enter>0){
        p.save();
        p.translate(0,floorY-237+509*(1-enter));
        p.scale(1.16,1.16);
        double press=ease(1.97,2.18,t)*(1-ease(2.43,2.7,t));
        double reach=ease(1.55,1.93,t)*(1-ease(2.5,2.76,t));
        const QPointF step=layer8_art::hops(ease(1.05,1.72,t)*(1-ease(2.56,3.02,t)),{-88,0},2);
        p.save();
        p.translate(QPointF(233,-12)+step);
        hamster(p,t,t<1.57?-1:0,0,6*press);
        p.restore();
        p.save();
        p.translate(-57,50);
        p.scale(.9,.9);
        layer8_art::button(p,press);
        p.restore();
        QPointF paw=QPointF(137,105)+step;
        paw+=(QPointF(-17,-67+36*press)-paw)*reach;
        layer8_art::arm(p,QPointF(152,97)+step,paw);
        p.save();
        p.translate(-357,189-27*arc(2.16,2.68,t));
        p.scale(1.69,1.69);
        beetle(p,t,1,t>1.55,0);
        glove(p,{83,-47-70*reach},-33*reach);
        p.restore();
        p.restore();
    }
    if(t>3.93){
        double drop=std::clamp((t-4.68)/.75,0.,1.);
        double y=screwY+(floorY-20-screwY)*drop*drop
                 -106*arc(5.43,5.88,t)-32*arc(5.88,6.1,t);
        double x=w*.14+57*drop+135*ease(5.43,6.3,t);
        p.save();
        p.translate(x,y);
        double size=ease(3.93,4.14,t)*(1-ease(6.15,6.3,t));
        p.scale(size,size);
        screw(p,{0,0},13*std::sin(t*37)*(1-drop)+720*drop+180*ease(5.43,5.88,t),arc(4.01,4.64,t)+arc(5.43,5.88,t));
        p.restore();
    }
}


inline void FubarScene::panels(QPainter &p,double t) const {
    using namespace fubar_art;
    int count=int(parts.size());
    for(int k=0;k<count;k++){
        // Restore in reading order. Once fixed, each piece goes back at its
        // original pixel coordinates so no seam remains after the crew leaves.
        int i=t<26?count-1-k:k;
        QRectF box=parts[i].box;
        QPointF center=box.center();
        double delay=6.32+.93*seed(i+10)+.33*(center.y()-bounds.top())/h;
        double age=std::clamp((t-delay)/1.09,0.,1.);
        double hit=age*age;
        double snap=29.02+4.43*i/std::max(1,count-1);
        double home=ease(snap-1.64,snap,t);
        double load=hit*(1-home);
        if(load<=0){
            p.drawImage(box.adjusted(0,0,.34,.34),source,crop(box));
            continue;
        }
        double jolt=arc(delay+1.09,delay+1.52,t);
        QPointF heap(center.x()*.78+(seed(i+97)-.5)*w*.18,
                     floorY-box.height()*.47-209*seed(i+671)-56*jolt);
        bool hangs=parts[i].hanging;
        if(hangs)heap={center.x(),bounds.top()+107+189*seed(i+11)};
        double offset=std::sin(t*13+i)*arc(snap-1.64,snap,t);
        QPointF at=center+(heap-center)*load+QPointF(13*offset,-5*offset);
        double angle=(hangs?23*std::sin(t*2+i)+13:62*(seed(i+7)-.5))*load;
        if(hangs){
            QPointF a(center.x()-box.width()*.22,bounds.top());
            QPointF b=at-QPointF(box.width()*.24,0);
            curve(p,a,(a+b)*.5+QPointF(24,35),b,ink,11);
            curve(p,a,(a+b)*.5+QPointF(24,35),b,gold,5);
        }
        p.save();
        p.translate(at);
        p.rotate(angle);
        QRectF faceBox(-box.width()/2,-box.height()/2,box.width(),box.height());
        plate(p,faceBox.adjusted(-4,-3,5,8),ink,4);
        p.drawImage(faceBox,source,crop(box));
        if(t>snap-1.67 && t<snap+.31){
            int crew=std::clamp(int(box.width()/59),2,9);
            double size=.56*ease(snap-1.67,snap-1.42,t)*(1-ease(snap,snap+.31,t));
            for(int j=0;j<crew;j++)
                ant(p,{box.width()*((j+.5)/crew-.5),box.height()/2+3},size,t,i+j,i%2);
        }
        p.restore();
    }
    QRectF strip(bounds.left(),floorY,w,bar);
    p.drawImage(strip,source,crop(strip));
    // Glyphs are synthetic. Never read terminal contents.
    if(t<10.73){
        static const QString letters="{}@_>|/0$#&1+=";
        for(int j=0;j<152;j++){
            double s=(t-6.56-2.4*seed(j))/1.66;
            if(s<0 || s>1)continue;
            QPointF a((seed(j+106)-.5)*w,bounds.top()+h*(.1+.9*s*s));
            p.save();
            p.translate(a);
            p.rotate(s*575*std::sin(j));
            plate(p,{-12,-16,24,31},ink,3);
            lettering(p,{-11,-19,22,34},letters.mid(j%letters.size(),1),23,j%2?mint:gold);
            p.restore();
        }
    }
}

inline void FubarScene::disaster(QPainter &p,double t) const {
    using namespace fubar_art;
    double open=ease(7.53,9.1,t)*(1-ease(26.68,28.8,t));
    plate(p,bounds,QColor(10,9,32,int(135*open)));
    p.save();
    p.translate(0,-h*ease(26.8,28.8,t));
    if(t>8.19)wires(p,t);
    if(t>8.6)modem(p,t);
    p.restore();
    burstPipe(p,t);
    if(t>8.65 && t<19.5){
        double volume=ease(8.65,12.21,t)*(1-ease(16.43,19.5,t));
        QPainterPath pool;
        pool.moveTo(bounds.left(),bounds.bottom());
        for(double x=bounds.left();x<bounds.right()+19;x+=16)
            pool.lineTo(x,bounds.bottom()-volume*(133+16*std::sin(x*.028+t*4)));
        pool.lineTo(bounds.right(),bounds.bottom());
        line(p,blue,5);
        p.setBrush(QColor(23,166,239,185));
        p.drawPath(pool);
    }
    if(t>10.4 && t<26.98){
        double rush=ease(10.4,11.93,t);
        double escape=ease(25.86,26.98,t);
        double buried=ease(18.8,20.78,t);
        double rise=ease(22.34,23.23,t);
        double right=ease(22.86,23.59,t);
        double dx=(w*.5+228)*(1-rush+escape);
        // Both characters sink out of sight before poking through the paper.
        p.save();
        p.translate(-376-dx,661+(h+90)*buried*(1-rise)-51*rise-38*arc(23.08,23.54,t));
        p.scale(1.98,1.98);
        beetle(p,t,rise>.5?0:1,true,1-rush+escape,true,rise>.2);
        if(rise<.4)extinguisher(p,t);
        else glove(p,{69,-32},15);
        p.restore();
        p.save();
        p.translate(373+dx,407+(h+110)*buried*(1-right)-19*right-30*arc(23.4,23.95,t));
        p.scale(1.21,1.21);
        hamster(p,t,right>.5?0:-1,1,-6+3*std::sin(t*6),right>.2);
        pebkac_art::paw(p,{-103,93},-13);
        p.restore();
    }
    if(t>14.09)logs(p,t);
}


inline void FubarScene::logs(QPainter &p,double t) const {
    using namespace fubar_art;
    double clear=ease(26.28,28.73,t);
    double press=ease(14.09,14.81,t)*(1-ease(20.21,21.19,t));
    if(press>0){
        p.save();
        p.translate(4*std::sin(t*93),614+(h*.5+176)*(1-press));
        printer(p,t);
        const char *warnings[]={"MISSING SCREW","DNS IS WET","NO CARRIER","LOG TOO LONG"};
        double feed=std::max(0.,t-14.58);
        double height=264*ease(0,.73,feed);
        p.save();
        p.setClipRect(QRectF(-159,-39-height,318,height));
        plate(p,{-158,-315,316,280},white,2);
        holes(p,{-154,-317,308,283},22);
        double scroll=feed*1.12+.11*feed*feed;
        for(int i=0;i<5;i++){
            int n=std::max(0,int(scroll)+i);
            double y=-286+66*i-66*std::fmod(scroll,1.);
            lettering(p,{-121,y,242,38},warnings[n%4],24,QColor(163,34,35));
            plate(p,{-113,y+39,219,5},steel);
            plate(p,{-113,y+50,154,4},steel);
        }
        p.restore();
        p.restore();
    }

    // Loose pages follow parabolic paths, then settle in overlapping rows.
    // A short history lets a mouse sweep leave a travelling gust behind it.
    const int across=int(w/116)+3;
    const int rows=int(h/172)+3;
    for(int row=0;row<rows;row++)for(int col=0;col<across;col++){
        int i=row*across+col;
        double order=(row+.88*seed(i))/rows;
        double flight=std::clamp((t-15.42-4.23*order)/1.48,0.,1.);
        if(flight<=0)continue;
        double x=-w/2-94+col*116+44*seed(i+55);
        double y=bounds.bottom()-38-(row+.4*seed(i+10))*72;
        double emerged=ease(21.53,23.24,t);
        y+=std::max(0.,635-y)*emerged;
        y+=std::min(0.,428-y)*arc(19.49,21.82,t)*.26;
        QPointF at(x*flight,372+(y-372)*flight-(701+480*seed(i+7))*flight*(1-flight));
        QPointF shift;
        for(const auto &g:gusts){
            double age=t-g.at;
            if(age<0 || age>1.14)continue;
            auto d=at-g.atPoint;
            double force=std::max(0.,1-std::hypot(d.x(),d.y())/427);
            shift+=(d+QPointF(0,-162))*(.72*force*arc(0,1.14,age));
        }
        double sweep=ease(.23*seed(i+48),.76+.24*seed(i),clear);
        at+=shift+QPointF((x<0?-1:1)*(w+331)*sweep,84*sweep);
        if(at.x()<bounds.left()-138 || at.x()>bounds.right()+138)continue;
        p.save();
        p.translate(at);
        p.rotate(38*(seed(i+5)-.5)+(1-flight)*491*(i%2?1:-1)+shift.y()*.21+179*sweep);
        p.drawImage(QPointF(-83,-55),pages[i%8]);
        p.restore();
    }
    if(t>23.19 && t<26.69){
        p.save();
        double punch=ease(23.19,23.56,t)+.069*arc(23.56,23.91,t);
        p.translate(0,134-(h+285)*ease(25.98,26.69,t));
        p.rotate(-2);
        p.scale(.86*punch,.86*punch);
        plate(p,{-494,-127,988,254},ink,12);
        plate(p,{-483,-118,966,236},white,4);
        holes(p,{-481,-118,962,236},33);
        lettering(p,{-440,-122,880,118},"FUBAR",98,QColor(182,30,46));
        lettering(p,{-440,-13,880,66},"Fouled Up Beyond All Recognition",46,ink);
        lettering(p,{-440,53,880,48},"The log files agree, in great detail.",34,ink,false);
        p.restore();
    }
}

inline void FubarScene::parade(QPainter &p,double t) const {
    using namespace fubar_art;
    double arrive=ease(26.15,27.84,t);
    double leave=ease(31.48,33.85,t);
    for(int row=0;row<2;row++){
        double size=row?.47:.76;
        double y=floorY-78*size-row*64;
        for(int i=0;i<int(w/58)+6;i++){
            double x=bounds.left()-209+77*i+(w+360)*(arrive-1+leave);
            x+=std::fmod(t*264,77.);
            if(x<bounds.left()-80 || x>bounds.right()+80)continue;
            ant(p,{x,y},size,t,i+row);
            if(i%4==1){
                p.save();
                p.translate(x,y-9+2*std::sin(t*21));
                p.rotate(-4);
                plate(p,{-45,-15,90,26},ink,5);
                stripes(p,{-39,-11,78,18});
                p.restore();
            }
        }
    }
}


// Work in coordinates relative to the right end of the real status strip.
// The curled corner masks the screw as it goes down, not a cross-fade.
inline void FubarScene::finish(QPainter &p,double t) const {
    using namespace fubar_art;
    double up=lift(t);
    double walk=ease(34.78,36.57,t);
    double exit=ease(44.7,45.93,t);
    double show=walk*(1-exit);
    double move1=ease(38.24,38.92,t),move2=ease(39.23,40.21,t);
    double push=arc(38.24,38.92,t)+arc(39.23,40.21,t);
    bool glance=t>41.52 && t<42.85;
    p.save();
    p.translate(bounds.right(),floorY);
    double tint=ease(33.89,34.39,t)*(1-exit);
    plate(p,{-w,-h+bar,w,h-bar},QColor(15,16,38,int(89*tint)));
    halo(p,{-601,-41},311,QColor(255,201,62,int(123*tint)));
    auto curl=[&](double x){
        double u=(x+544)/544;
        return -191*up*u*u;
    };
    QPainterPath gap;
    gap.moveTo(-544,0);
    gap.quadTo(-272,0,0,curl(0));
    gap.lineTo(0,bar);
    gap.lineTo(-544,bar);
    gap.closeSubpath();
    if(up>0)p.fillPath(gap,blend(-182,17,QColor(64,43,69),ink));

    double roll=ease(33.9,34.39,t);
    double sx=-604-99*(1-roll)+154*move1+239*move2;
    // Roll farther into a tall curl so the screw clears the lower edge of
    // the strip, with room to see it before the hamster lets go.
    double clearance=std::min(183.,bar+46);
    double inside=544*(std::sqrt(clearance/191)-1);
    sx+=std::max(0.,inside+211)*ease(39.78,40.21,t);
    if(roll>0 && t<41.24){
        p.save();
        if(move2>.85)p.setClipPath(gap);
        p.translate(sx,-20-37*arc(33.92,34.25,t)-9*push);
        p.scale(1.31*roll,1.31*roll);
        screw(p,{0,0},360*roll+360*move1+540*move2,arc(34.11,34.92,t)+.58*arc(36.39,37.21,t));
        p.restore();
    }

    if(show>0){
        double bx=-918-(w-570)*(1-walk)+228*move2+68*move1;
        double by=-16+498*exit;
        p.save();
        p.translate(bx,by);
        p.scale(1.78,1.78);
        p.rotate(7*push-5*arc(41.64,42.62,t));
        beetle(p,t,t>42.85?0:1,glance,arc(34.78,36.57,t)+push*.63);
        p.restore();
        double reset=ease(40.18,40.84,t);
        double tip=-698+181*move1-41*arc(38.92,39.23,t)+203*move2-84*reset;
        double swing=-8-25*arc(38.92,39.23,t)-45*arc(40.18,40.84,t)+498*exit;
        broom(p,{bx+78,by-70},{tip-(w-570)*(1-walk),swing},push);
        for(int i=0;i<14;i++){
            if(push>.01)disc(p,{tip+38+seed(i)*81*push,-27-54*push*seed(i+12)},push*5,white);
        }

        double hx=-195+533*(1-walk);
        double hy=-239-91*up+523*exit;
        p.save();
        p.translate(hx,hy);
        p.scale(1.1,1.1);
        p.rotate(-19*up);
        hamster(p,t,t>42.85?0:-1,glance?1:0,19*up-4*arc(41.72,42.59,t),false,true);
        pebkac_art::paw(p,{-101,117},-8);
        p.restore();
        QPointF paw(hx+113,hy+135);
        double hold=ease(36.35,36.96,t)*(1-ease(41.27,41.79,t));
        paw+=(QPointF(-41,curl(-41)+bar*.36)-paw)*hold;
        layer8_art::arm(p,{hx+81+32*up,hy+106-30*up},paw);
        if(up>0){
            // Shear narrow slices so icons and text follow the curve. When
            // chrome is hidden, the same curl uses the bottom edge instead.
            for(int i=0;i<68;i++){
                double x=-544+i*8.;
                p.save();
                p.translate(x,curl(x));
                p.shear(0,(curl(x+8)-curl(x))/8);
                QRectF strip(bounds.right()+x,floorY,8,bar);
                p.drawImage(QRectF(0,0,8.65,bar),source,crop(strip));
                plate(p,{0,0,8.65,bar},QColor(255,211,103,int(57*up)));
                p.restore();
            }
            line(p,ink,5);
            QPainterPath edge;
            edge.moveTo(-544,0);
            edge.quadTo(-272,0,0,curl(0));
            p.drawPath(edge);
            line(p,gold,3);
            p.drawPath(edge.translated(0,3));
        }
        if(hold>0){
            p.save();
            p.translate(paw);
            p.scale(1.44,1.44);
            pebkac_art::paw(p,{0,0},-16);
            p.restore();
        }
    }
    p.restore();

    if(t>42.2){
        double glide=ease(42.2,42.8,t)*(1-ease(44.84,45.88,t));
        double feed=ease(42.61,43.59,t);
        p.save();
        p.translate(0,103-(h*.5+274)*(1-glide));
        plate(p,{-335,-86,670,153},ink,21);
        plate(p,{-326,-77,652,136},steel,16);
        plate(p,{-300,-12,600,46},ink,6);
        lettering(p,{-243,-77,486,65},"SYSTEM LOG",37,white);
        for(int side:{-1,1})light(p,{side*272.,-44},10,t<43.61?gold:mint);
        p.setClipRect(QRectF(-290,11,580,229));
        p.translate(0,-211*(1-feed));
        plate(p,{-286,0,572,222},ink,6);
        plate(p,{-277,0,554,213},white,4);
        holes(p,{-274,11,548,199},29);
        lettering(p,{-234,36,468,64},"SYSTEM STATUS",37,ink);
        plate(p,{-228,102,456,3},ink);
        lettering(p,{-230,109,460,77},"ALL CHECKS PASSED.",46,QColor(7,107,71));
        p.restore();
    }
}
#endif
