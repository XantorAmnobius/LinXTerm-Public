#ifndef LINXTERM_PEBKAC_SCENE_H
#define LINXTERM_PEBKAC_SCENE_H

#include "pebkac_art.h"

// One room, one in-memory picture of LinXTerm and one rather short detective.
class PebkacScene {
public:
    static constexpr double duration(){return 30.;}
    static constexpr double stillTime(){return 25.35;}
    bool empty() const {return source.isNull();}
    double lastMove() const {return moved;}

    void prepare(const QImage &picture){
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1280.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        moved=-10;
        room=QImage(source.size(),QImage::Format_RGB32);
        output=QImage(source.size(),QImage::Format_RGB32);
        QPainter p(&room);
        view(p);
        pebkac_art::office(p,w,h,screen);
    }

    void touch(double x,double y,double t){
        if(t<3.15 || t>17.35)return;
        if(t-moved>.8)start=t;
        moved=t;
        target={(x-.5)*w,405+(y-.5)*h};
    }

    const QImage &frame(double t){
        using namespace pebkac_art;
        if(empty() || t<=.16 || t>=29.86)return source;
        QPainter p(&output);
        view(p);
        double open=ease(.16,2.26,t)*(1-ease(28.26,29.86,t));
        QRectF full(-w/2,405-h/2,w,h);
        // Start and finish with the exact window, pulling the camera back
        // from the picture on the desk.
        if(open<1){
            p.translate((full.topLeft()-screen.topLeft())*(1-open)+screen.topLeft());
            p.scale(1+(full.width()/screen.width()-1)*(1-open),
                    1+(full.height()/screen.height()-1)*(1-open));
            p.translate(-screen.topLeft());
        }
        p.drawImage(full,room);
        p.drawImage(screen,source);
        halo(p,{-245,220},195,QColor(255,229,165,int(39*open)));
        double focus=ease(17.92,19.06,t)*(1-ease(27.42,28.25,t));
        p.fillRect(full,QColor(13,12,29,int(123*focus)));
        const double tilt=arc(8.81,10.38,t)*std::sin((t-8.81)*15)*8;
        const double travel=ride(t);
        const double chairX=316-258*ease(21.53,22.48,t)+travel;
        double sink=16*arc(23.29,23.68,t)-5*arc(23.68,24.05,t);
        chair(p,chairX,tilt+3*arc(25.6,27.13,t),sink,chairX-316);
        if(open<1)return output;
        if(t<10.62)inspection(p,t);
        if(t>=9.51 && t<28.2)clues(p,t);
        if(t<28.24)detective(p,t,sink);
        if(t>23.6)verdict(p,t);
        return output;
    }

private:
    QImage source,room,output;
    const static inline QRectF screen{-477,56,416,232};
    QPointF target;
    double scale=1,w=0,h=0,moved=-10,start=0;

    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(w/2,(h-810)/2);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
        p.setRenderHint(QPainter::Antialiasing);
    }

    static QPointF mix(QPointF a,QPointF b,double u){return a+(b-a)*u;}
    double ride(double t) const {
        double u=std::clamp((t-25.57)/2.65,0.,1.);
        return (w/2+213)*u*u*(1.72-.72*u);
    }

    // A loop starts just in front of the chair. Both the nose and the
    // footprints follow the same route back to the detective's starting spot.
    static QPointF trail(double u){
        u=std::clamp(u,0.,1.);
        double phase=6.283185307*u;
        return {58*(1-u)+455*std::sin(phase),650-66*std::cos(phase)+26*u};
    }

    static void clues(QPainter &p,double t){
        using namespace pebkac_art;
        p.save();
        p.setOpacity(1-ease(27.13,28.19,t));
        const double head=(t-10.41)/7.65;
        for(int i=0;i<32;i++){
            double f=(i+.5)/32;
            // Accumulate more prints around the turns.
            double u=f-.04*std::sin(12.56637*f);
            if(u>head+.115)continue;
            double show=ease(u-.115,u-.078,head);
            QPointF pt=trail(u),dir=trail(u+.002)-trail(u-.002);
            double a=std::atan2(dir.y(),dir.x());
            QPointF step=pt+QPointF(-std::sin(a),std::cos(a))*(i%2?10:-10);
            double strength=std::clamp(1-std::abs(head+.05-u)*8.,0.,1.);
            halo(p,step,37,QColor(255,196,57,int(97*strength*show)));
            print(p,step,show*(1.06+.19*strength),90+a*57.2958,ink);
            print(p,step,show*(.82+.17*strength),90+a*57.2958,
                  QColor(255,165+int(strength*55),71+int(strength*85)));
        }
        p.restore();
    }

    static void inspection(QPainter &p,double t){
        using namespace pebkac_art;
        for(int i=0;i<3;i++){
            const double at=i==0?4.76:i==1?6.52:8.87;
            const double size=ease(at,at+.22,t)*(1-ease(at+1.09,at+1.48,t));
            if(size<=.01)continue;
            p.save();
            p.translate(i==2?492:-78,i==0?284:i==1?122:221);
            p.scale(size,size);
            ellipse(p,{0,0},43,43,i==2?gold:teal,6);
            if(i==2){
                lettering(p,{-27,-40,54,80},"?",56,ink);
                for(int side:{-1,1}){
                    line(p,gold,5);
                    p.drawLine(QPointF(side*52,0),QPointF(side*73,-7));
                    p.drawLine(QPointF(side*48,-21),QPointF(side*62,-39));
                }
            }else{
                line(p,paper,9);
                p.drawLine(-19,1,-6,16);
                p.drawLine(-6,16,21,-14);
            }
            p.restore();
        }
    }

    // Sample only the patch inside the brass rim. The copy is made before
    // drawing the lens, so moving it can never pick up a previous reflection.
    void glass(QPainter &p,QPointF pt,QPointF grip,double radius,double steer) const {
        using namespace pebkac_art;
        if(radius<2)return;
        QPointF v=grip-pt;
        const double length=std::hypot(v.x(),v.y());
        if(length>radius){
            // When the user takes the lens out of reach it travels freely.
            double handle=length+22-steer*std::max(0.,length-148);
            QPointF end=pt+v*(handle/length);
            line(p,ink,27);
            p.drawLine(pt+v*(radius/length),end);
            line(p,QColor(133,64,44),17);
            p.drawLine(pt+v*(radius/length),end);
            line(p,gold,17);
            p.drawLine(pt+v*(radius/length),pt+v*((radius+16)/length));
        }
        const double half=radius*.525;
        QRectF box(pt.x()-radius,pt.y()-radius,2*radius,2*radius);
        QRectF patch(pt.x()-half,pt.y()-half,2*half,2*half);
        QImage detail=output.copy(p.transform().mapRect(patch).toAlignedRect());
        QPainterPath edge;
        edge.addEllipse(box);
        p.save();
        p.setClipPath(edge);
        p.drawImage(box,detail);
        p.fillRect(box,blend(box.top(),box.bottom(),QColor(124,234,230,53),QColor(186,245,255,10)));
        p.restore();
        line(p,ink,17);
        p.drawEllipse(box);
        line(p,gold,9);
        p.drawEllipse(box);
        line(p,paper,4);
        p.drawArc(box,37*16,113*16);
        line(p,QColor(255,255,255,174),6);
        p.drawArc(box.adjusted(15,15,-15,-15),107*16,39*16);
        ellipse(p,pt+QPointF(-.77*radius,-.31*radius),3,3,Qt::white);
    }

    void detective(QPainter &p,double t,double sink) const;
    static void verdict(QPainter &p,double t);
};

inline void PebkacScene::detective(QPainter &p,double t,double sink) const {
    using namespace pebkac_art;
    double trailTime=(t-10.61)/7.64;
    double enter=ease(2.31,4.02,t);
    double search=ease(6.64,8.67,t);
    double returnHome=ease(17.61,18.65,t);
    double alarm=ease(18.83,19.21,t)*(1-ease(20.4,20.76,t));
    double guilt=ease(20.25,21.16,t);
    double hide=ease(21.36,22.34,t);
    double seated=ease(22.55,23.35,t);
    double jump=arc(22.55,23.35,t);
    double trot=arc(2.31,4.02,t)+arc(6.64,8.67,t)+ease(10.56,11.04,t)*(1-ease(17.8,18.31,t));
    double bob=std::sin(t*14.5)*trot;
    double zoom=.83+.36*ease(16.67,18.64,t)-.25*seated;
    double x=-w/2-229+(w/2-168)*enter+455*search;
    QPointF ground(x,597);
    ground=mix(ground,trail(trailTime)-QPointF(0,47),ease(10.14,11.25,t));
    ground=mix(ground,{58,645},returnHome);
    ground+=QPointF(ride(t),0);
    double toe=ground.y()-148*seated-128*jump+sink;
    double y=toe-169*zoom-11*std::abs(bob)+2*std::sin(t*4)+23*arc(23.25,23.61,t);
    QPointF origin(ground.x(),y);
    if(origin.x()<-w/2-211 || origin.x()>w/2+213)return;
    double tilt=3*bob-9*arc(4.1,5.24,t)+9*arc(8.9,9.65,t)
               +9*arc(18.27,19.64,t)-8*guilt+6*seated+6*arc(25.71,27.9,t);
    double swish=seated*std::sin(9*t);
    double lift=ease(18.42,19.17,t)*(1-ease(21.24,21.78,t));
    QPointF left(-52,169+16*bob+13*swish),right(52,169-16*bob-13*swish);
    right=mix(right,{63,134},lift);
    right+=QPointF(16,5)*jump;
    left+=QPointF(-16,5)*jump;
    QPointF glassAt=origin+QPointF(149,-56);
    glassAt=mix(glassAt,{-227+51*std::sin(5*t),351},ease(3.53,4.04,t));
    glassAt=mix(glassAt,{-239+64*std::cos(4*t),214+24*std::sin(t*4)},ease(5.12,6.04,t));
    glassAt=mix(glassAt,origin+QPointF(156,-33),ease(6.73,7.22,t));
    glassAt=mix(glassAt,{292+54*std::sin(4*t),352+59*std::cos(t*4)},ease(7.86,8.63,t));
    glassAt=mix(glassAt,trail(trailTime+.069),ease(9.57,10.86,t));
    glassAt=mix(glassAt,origin+right*zoom,ease(18.1,18.96,t));
    glassAt=mix(glassAt,origin+QPointF(208,70),ease(21.22,21.85,t));
    double steer=ease(start,start+.16,t)*(1-ease(moved+.55,moved+1.18,t))*(1-ease(17.36,17.98,t));
    const double radius=69+8*lift;
    QPointF aim(std::clamp(target.x(),-w/2+radius+9,w/2-radius-9),
                std::clamp(target.y(),405-h/2+radius+9,405+h/2-radius-9));
    glassAt=mix(glassAt,aim,steer);
    QPointF sight=glassAt-origin;
    sight/=std::max(1.,std::hypot(sight.x(),sight.y()));
    sight=mix(sight,{0,0},ease(19.84,20.3,t));
    sight=mix(sight,{-.93,.02},arc(21.68,22.68,t)+arc(26.26,27.69,t));
    double raise=ease(5.11,5.89,t)*(1-ease(6.72,7.38,t));
    QPointF hand(134+15*sight.x(),77+44*sight.y()-99*raise);
    hand=mix(hand,{156,81},lift);
    hand=mix(hand,{82,96},hide);
    hand=mix(hand,{94,107+4*swish},seated);
    // Change hands at the turns so the handle stays clear of the face.
    double pass=ease(11.85,12.37,t)*(1-ease(15.65,16.21,t));
    hand=mix(hand,{94,103},pass);
    QPointF idle(-94-54*pass,101+12*bob+7*swish+18*pass);
    QPointF grip=origin+mix(hand,idle,pass)*zoom;

    p.save();
    if(seated<1)ellipse(p,ground,zoom*(129-61*jump),17,QColor(23,13,34,int(100*(1-seated))));
    p.translate(origin);
    p.scale(zoom,zoom);
    sleeve(p,-1,idle);
    sleeve(p,1,hand);
    coat(p);
    double soles=.88*seated;
    foot(p,left,soles,-1);
    if(lift<=0)foot(p,right,soles,1);
    head(p,t,sight,alarm,guilt,tilt);
    if(lift>0)foot(p,right,lift,1);
    if(alarm>.01){
        p.setOpacity(alarm);
        for(int i=0;i<3;i++){
            line(p,gold,7);
            p.drawLine(QPointF(112+i*18,-137+i*22),QPointF(129+i*26,-167+i*25));
        }
    }
    p.restore();
    if(hide<1){
        double vanish=ease(21.8,22.34,t);
        p.save();
        if(vanish>0){
            // Pass the glass behind his right hip, out of sight.
            p.setClipRect(QRectF(origin.x()+zoom*96,0,w,810));
            glassAt=mix(glassAt,origin,vanish);
        }
        glass(p,glassAt,grip,radius,steer);
        p.restore();
    }
    p.save();
    p.translate(origin);
    p.scale(zoom,zoom);
    paw(p,idle,19);
    paw(p,hand,-21);
    p.restore();
}

inline void PebkacScene::verdict(QPainter &p,double t){
    using namespace pebkac_art;
    double show=ease(23.61,24.17,t)*(1-ease(27.64,28.23,t));
    if(show<=0)return;
    p.save();
    p.translate(0,101-218*(1-show));
    p.setOpacity(show);
    p.rotate(-1.4+3*arc(23.85,24.34,t));
    plate(p,{-419,-76,842,165},QColor(22,13,26,112),9);
    plate(p,{-424,-84,848,164},ink,9);
    plate(p,{-418,-78,836,152},blend(-73,88,QColor(255,242,202),QColor(247,206,144)),6);
    for(double y:{-65.,58.})plate(p,{-397,y,794,2},QColor(160,103,71));
    p.save();
    p.translate(-258,-3);
    p.rotate(-5);
    double punch=1+arc(24.11,24.46,t)*.17;
    p.scale(punch,punch);
    QColor red(174,52,42);
    line(p,red,5);
    p.drawRoundedRect(QRectF(-116,-34,232,68),5,5);
    lettering(p,{-110,-32,220,64},"PEBKAC",45,red);
    p.restore();
    bug_art::label(p,{-114,-57,493,35},22,teal,"DIAGNOSIS COMPLETE");
    lettering(p,{-116,-31,508,52},"The chair is fine.",42,ink);
    lettering(p,{-117,19,508,34},"Problem Exists Between Keyboard And Chair",22,ink,false);
    p.restore();
}

#endif
