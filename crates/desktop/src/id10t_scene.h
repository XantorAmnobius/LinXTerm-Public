#ifndef LINXTERM_ID10T_SCENE_H
#define LINXTERM_ID10T_SCENE_H

#include "id10t_art.h"

// The scanner, firmware update and both switches only exist in this picture.
class Id10tScene {
public:
    static constexpr double duration(){return 39.;}
    static constexpr double stillTime(){return 36.74;}
    bool empty() const {return source.isNull();}
    double lastMove() const {return moved;}

    void prepare(const QImage &picture){
        source=picture.convertToFormat(QImage::Format_RGB32);
        scale=std::min(source.width()/1320.,source.height()/810.);
        w=source.width()/scale;
        h=source.height()/scale;
        bounds=QRectF(-w/2,405-h/2,w,h);
        moved=-10;
        distance=0;
        output=QImage(source.size(),QImage::Format_RGB32);
        lab=QImage(source.size(),QImage::Format_RGB32);
        lab.fill(layer8_art::ink.rgb());
        QPainter p(&lab);
        view(p);
        id10t_art::bench(p,bounds);
    }

    // Integrate a brief push on each movement. Even rapid input only renews
    // the current push and cannot rewind the wheel or skip the 99% pause.
    void touch(double t){
        if(t<10 || t>=17.9)return;
        distance+=extra(t);
        moved=t;
    }

    int percent(double t) const {
        if(t>=24.21)return 100;
        if(t>=18.8)return 99;
        double f=travel(t,10,18.8)/8.4;
        return std::min(98,int(99*f+std::min(6.,distance+extra(t))*(1-f)));
    }

    const QImage &frame(double t){
        using namespace id10t_art;
        if(empty() || t<=.16 || t>=38.88)return source;
        QPainter p(&output);
        p.drawImage(0,0,lab);
        view(p);
        if(t<26.61)update(p,t);
        else reveal(p,t);
        // Sliding shutters cut from the wide shot to the workbench.
        if(t>26.06 && t<27.16){
            double shut=ease(26.06,26.6,t)*(1-ease(26.62,27.16,t));
            for(int s:{-1,1}){
                p.save();
                p.scale(s,1);
                double x=(w*.5+12)*(1-shut)-9;
                plate(p,{x,bounds.top(),w/2+12,h},ink);
                plate(p,{x+16,bounds.top(),w/2,h},lagoon);
                for(double y=bounds.top();y<bounds.bottom();y+=67){
                    plate(p,{x+29,y,w/2,57},alloy,6);
                    plate(p,{x+29,y+10,w/2,42},lagoon,6);
                }
                for(double y=bounds.top();y<bounds.bottom();y+=48)
                    face(p,{{x,y},{x+26,y+16},{x+26,y+36},{x,y+20}},gold);
                p.restore();
            }
        }
        if(t>37.65){
            double restore=ease(37.65,38.88,t);
            double x=w*restore;
            p.drawImage(QRectF(-x/2,bounds.top(),x,h),source,
                        QRectF((w-x)*scale/2,0,x*scale,source.height()));
            for(int s:{-1,1})plate(p,{s*x/2-3,bounds.top(),6,h},mint);
        }
        return output;
    }

private:
    QImage source,lab,output;
    QRectF bounds;
    double w=0,h=0,scale=1,moved=-10,distance=0;
    void view(QPainter &p) const {
        p.scale(scale,scale);
        p.translate(-bounds.topLeft());
        p.setRenderHint(QPainter::Antialiasing);
        p.setRenderHint(QPainter::SmoothPixmapTransform);
    }

    static double travel(double t,double a,double b){
        double dt=std::clamp(t-a,0.,b-a);
        if(dt<.4)return dt*dt/.8;
        double left=b-a-dt;
        if(left<.4)return b-a-.4-left*left/.8;
        return dt-.2;
    }
    double extra(double t) const {
        if(moved<0)return 0;
        double dt=std::clamp(std::min(18.4,t)-moved,0.,.92);
        return dt*(1-.5*dt/.92);
    }

    void meter(QPainter &p,double t) const;
    void update(QPainter &p,double t) const;
    void reveal(QPainter &p,double t) const;
};

inline void Id10tScene::meter(QPainter &p,double t) const {
    using namespace id10t_art;
    int value=percent(t);
    bool stalled=value==99;
    QColor color=stalled?gold:mint;
    double width=w-196;
    plate(p,{-w/2+17,676,w-34,117},ink,18);
    plate(p,{-w/2+24,691,width+4,83},alloy,12);
    plate(p,{-w/2+30,697,width-8,71},ink,8);
    double dx=(width-23)/50;
    for(int i=0;i<50;i++){
        double x=-w/2+37+dx*i;
        plate(p,{x,703,dx-3,59},lagoon,4);
        double part=std::clamp(value*.5-i,0.,1.);
        if(part>0){
            plate(p,{x,703,(dx-3)*part,59},blend(703,768,color,stalled?orange:QColor(1,156,133)),3);
            plate(p,{x,707,(dx-3)*part,9},QColor(255,255,255,141),2);
        }
    }
    if(t<10)lettering(p,{-w/2+42,697,width-32,69},"USER FIRMWARE",35,white);
    if(stalled)halo(p,{w/2-91,734},106,QColor(240,121,32,int(72+49*std::sin(11*t))));
    lettering(p,{w/2-166,688,151,91},QString::number(value)+"%",53,color);
}

inline void Id10tScene::update(QPainter &p,double t) const {
    using namespace id10t_art;
    const double normal=ease(10,10.4,t)*(1-ease(18.4,18.8,t));
    const double turbo=ease(21.94,22.34,t)*(1-ease(23.81,24.21,t));
    const double drive=normal+turbo;
    const double speed=drive+turbo*1.3+normal*(1-ease(moved,moved+.92,t));
    const double angle=119*(travel(t,10,18.8)+.83*(distance+extra(t)))+304*travel(t,21.94,24.21);
    const double phase=angle*.118;
    const bool pass=t>=3.68,bad=t>=6.74,done=t>=24.21;
    const double hunger=ease(18.37,18.94,t)*(1-ease(20.91,21.63,t));
    const double offer=ease(20.57,21.58,t)*(1-ease(24.44,25.38,t));
    const double hop=ease(8.49,9.63,t);
    const double jump=arc(8.49,9.63,t);
    // Behind the drive belt the window itself is the computer under test.
    for(int k=0;k<3;k++){
        QPointF a(-414+62*k,379),b(-39+21*k,354+37*k),via(-264,676-43*k);
        curve(p,a,via,b,ink,29);
        curve(p,a,via,b,k==0?orange:k==1?aqua:gold,14);
    }
    plate(p,{-592,128,429,271},ink,21);
    plate(p,{-581,139,407,250},alloy,12);
    plate(p,{-574,147,393,235},ink,11);
    QRectF screen(-564,156,373,214);
    QSizeF fit=QSizeF(w,h).scaled(screen.size(),Qt::KeepAspectRatio);
    screen.setSize(fit);
    screen.moveCenter({-377,263});
    p.drawImage(screen,source);
    if(pass){
        plate(p,{-570,278,386,85},QColor(10,27,47,234),8);
        lettering(p,{-561,279,368,80},"COMPUTER OK",39,mint);
    }
    // Dynamo housing, belts and a moving needle convey the extra speed.
    plate(p,{-150,143,146,320},ink,26);
    plate(p,{-143,151,132,305},alloy,18);
    disc(p,{-77,226},64,ink);
    disc(p,{-77,226},56,white);
    p.save();
    p.translate(-77,226);
    for(int i=0;i<11;i++){
        p.save();
        p.rotate(-106+21.2*i);
        line(p,i<8?lagoon:red,5);
        p.drawLine(0,-44,0,-37);
        p.restore();
    }
    p.rotate(-106+std::min(209.,speed*83)+4*drive*std::sin(t*19));
    line(p,red,7);
    p.drawLine(0,0,0,-40);
    disc(p,{0,0},9,ink);
    p.restore();
    for(int i=0;i<6;i++)plate(p,{-119,308.+21*i,84,13},ink,5);
    wheel(p,angle,speed,turbo>.1);
    for(int side:{-1,1}){
        QPointF a(-73,535+side*62),b(16,511+side*44);
        curve(p,a,(a+b)*.5,b,ink,11);
    }
    layer8_art::cog(p,{-73,535},-angle*2.4,gold,51);
    layer8_art::cog(p,{16,511},angle*3.2,alloy,37);
    // Right-hand mounting step. The hamster jumps over the rim to land
    // on the running surface, and shortens his stride as the axle stops.
    plate(p,{427,506,187,157},ink,17);
    plate(p,{438,518,165,139},lagoon,11);
    stripes(p,{433,515,175,27});
    for(int i=0;i<3;i++)plate(p,{466,565.+i*24,113,12},ink,4);
    const double size=.72+hop*.13;
    QPointF hamster(513-341*hop+42*hunger-44*turbo,
                    507+57*hop-114*jump-202*size);
    p.save();
    p.translate(hamster);
    p.scale(size,size);
    runner(p,t,phase,drive,hunger,jump,arc(6.73,8.57,t)+arc(20.94,21.98,t));
    p.restore();
    if(turbo>0){
        for(int i=0;i<6;i++)layer8_art::sparks(p,{-42,501},t-22.12-i*.27,12);
    }

    // The beetle swaps the scanner for a sunflower seed at 99%.
    double aim=ease(4.04,4.92,t);
    double walk=ease(1.19,2.09,t);
    double stride=(1-walk+arc(20.57,21.58,t)+arc(24.44,25.38,t))*std::sin(t*23);
    QPointF tech(-417-462*(1-walk)+188*offer,663-14*std::abs(stride)-30*offer);
    p.save();
    p.translate(tech);
    p.scale(1.52,1.52);
    scientist(p,t,t<4?0:1,bad && t<8.35,false,6*stride-7*offer);
    p.restore();
    QPointF elbow=tech+QPointF(73,-58);
    double raise=1-ease(8.13,8.91,t);
    QPointF grip=tech+QPointF(137+51*aim*raise+31*offer,-60-(154-96*aim)*raise-136*offer);
    sleeve(p,elbow,grip,39);
    if(raise>.1){
        p.save();
        p.translate(grip);
        p.scale(raise,raise);
        p.rotate(-27+97*aim);
        plate(p,{-20,-52,40,87},ink,11);
        plate(p,{-12,-52,24,83},alloy,6);
        plate(p,{-44,-87,88,57},ink,12);
        plate(p,{-35,-78,70,17},aim<.5?mint:gold,5);
        disc(p,{0,-46},6,red);
        p.restore();
    }
    const double delivery=ease(24.44,25.38,t);
    if(t>=20.57 && t<25.64){
        QPointF target=grip+QPointF(16,-43);
        target+=(hamster+QPointF(-6,41)-target)*delivery;
        target-=QPointF(0,138*arc(24.44,25.38,t));
        halo(p,target,107,QColor(255,230,114,int(169*(1-ease(25.22,25.57,t)))));
        sunflower(p,target,ease(20.57,21.22,t)*(1-ease(25.27,25.64,t)));
        if(t<22 || (t>24.62 && t<25.45))sparkles(p,target,63,t);
    }
    p.save();
    p.translate(grip);
    p.scale(1.48,1.48);
    glove(p,{0,0},-11);
    p.restore();
    bool pc=t>=2.02 && t<3.68;
    if(pc || (t>=4.94 && t<6.74)){
        double scan=pc?ease(2.02,3.68,t):ease(4.94,6.74,t);
        double x=pc?-377:512,y=pc?159+196*scan:262+233*scan;
        double r=pc?179:112;
        QPointF tip=grip+(pc?QPointF(-31,-71):QPointF(67,-24));
        face(p,{tip,{x-r,y},{x+r,y}},pc?QColor(74,255,184,66):QColor(255,136,87,92));
        line(p,pc?mint:gold,9);
        p.drawLine(QPointF(x-r,y),QPointF(x+r,y));
        halo(p,tip,57,pc?mint:gold);
    }
    QString message=t<2.02?"SYSTEM DIAGNOSTICS":!pass?"SCANNING COMPUTER":
                    t<4.94?"COMPUTER OK":!bad?"SCANNING USER":
                    t<8.49?"ID10T ERROR DETECTED":t<18.8?"UPDATING USER FIRMWARE":
                    t<21.94?"UPDATE STALLED":!done?"UPDATING USER FIRMWARE":"USER FIRMWARE UPDATED SUCCESSFULLY";
    QColor color=bad && t<8.49?red:(pass && t<4.94) || done?mint:t>=18.8 && !done?gold:white;
    console(p,w,message,color);
    meter(p,t);
    if(t<1.85){
        double f=ease(.16,1.85,t);
        QRectF window(bounds.topLeft()*(1-f)+screen.topLeft()*f,bounds.size()*(1-f)+fit*f);
        p.drawImage(window,source);
        line(p,aqua,6);
        p.drawRect(window);
    }
}

// Close-up. The original switch remains under glass for the whole reveal.
// Draw the spare behind the edge of the pouch until the last tug frees it.
inline void Id10tScene::reveal(QPainter &p,double t) const {
    using namespace id10t_art;
    const double slam=ease(29.12,29.5,t);
    const double flinch=arc(29.5,29.94,t);
    const double pop=arc(35.36,35.99,t);
    const double swell=ease(31.65,32.97,t)*(1-ease(35.08,35.51,t));
    const double tug=arc(33.13,33.97,t)+arc(34.08,34.88,t);
    const double pull=.23*ease(33.13,33.97,t)+.35*ease(34.08,34.88,t)
                       +.42*ease(34.9,35.69,t)+.049*tug;
    const double reach=ease(28.53,29.12,t)*(1-ease(29.16,29.5,t));
    // Over to the button, and away from it when the lid comes down.
    const QPointF step=layer8_art::hops(ease(27.84,28.82,t)*(1-ease(29.38,30.21,t)),{-168,0},3,20);
    const double fish=ease(31.92,33.09,t);
    const double rise=ease(27.44,28.16,t);
    const double sigh=arc(30.12,31.62,t);
    const bool surprised=t>=35.36;
    plate(p,bounds,QColor(12,17,43,137));
    halo(p,{318,447},694,QColor(4,188,162,121));
    halo(p,{-416,444},461,QColor(69,175,225,123));
    console(p,w,"USER FIRMWARE UPDATED SUCCESSFULLY",mint);
    lettering(p,{-504,113,1008,70},"The user is up to date.",43,white);
    plate(p,{bounds.left(),652,w,bounds.bottom()-652},ink);
    plate(p,{bounds.left(),664,w,98},blend(664,764,alloy,lagoon));
    stripes(p,{bounds.left(),769,w,22});

    p.save();
    p.translate(-417-8*pop,662+11*sigh-39*pop);
    p.scale(1.93,1.93);
    scientist(p,t,t>36.36?0:1,surprised || (t>28.44 && t<29.56),
              t>30.19 && t<31.82,6*sigh-9*pop+6*flinch);
    p.restore();
    // The automated switch rises on a plinth from below the bench.
    plate(p,{-291,709,365,29},ink,8);
    plate(p,{-281,716,345,9},lagoon,4);
    p.save();
    p.setClipRect(QRectF(bounds.left(),182,w,534));
    p.translate(-106,576+314*(1-rise)-9*arc(28.16,28.49,t));
    p.scale(.932,.932);
    layer8_art::button(p,0);
    p.restore();

    QPointF head=QPointF(386+12*tug+19*pop,382+6*std::sin(t*3)-18*flinch)+step;
    p.save();
    p.translate(head);
    p.scale(1.53,1.53);
    pebkac_art::coat(p);
    pebkac_art::sleeve(p,1,{96,117});
    pebkac_art::paw(p,{96,117},16);
    for(int s:{-1,1})pebkac_art::foot(p,{s*60.,186},1,s);
    double eyes=-1+ease(29.71,30.63,t)-ease(31.72,32.68,t)+ease(35.95,36.64,t);
    pebkac_art::head(p,t-26.6,{eyes,t<30?.6:-.17},flinch,.21+.7*swell,
                      4*reach-3*tug+7*pop,false);
    p.restore();

    const QPointF cheek=head+QPointF(-162,64);
    if(swell>0){
        p.save();
        p.translate(cheek);
        p.scale(swell,swell);
        // Blend back into the cream fur on the inside of the cheek.
        QPainterPath pouch;
        pouch.moveTo(-13,-46);
        pouch.cubicTo(-105,-47,-128,66,-15,68);
        pouch.quadTo(30,68,69,26);
        line(p,pebkac_art::ink,10);
        p.setBrush(blend(-30,65,QColor(255,247,208),QColor(255,218,155)));
        p.drawPath(pouch);
        pebkac_art::ellipse(p,{5,7},48,49,QColor(255,230,178));
        pebkac_art::ellipse(p,{-41,0},26,14,QColor(250,147,109));
        if(fish>0)pebkac_art::ellipse(p,{-67,4},14*fish,fish*(16+18*tug),pebkac_art::ink);
        for(int i=0;i<3;i++)curve(p,{-86.,14.+i*11},{-111.,8.+i*12},{-125.,10.+i*15},ink,4);
        p.restore();
    }

    // The bug beats the paw to the button. His glove stays on the lid
    // through the swing, impact and rebound before returning to his side.
    double lift=ease(28.48,29.13,t);
    double angle=-66*(1-slam)-5*arc(29.5,29.71,t);
    double bolt=ease(29.67,29.81,t);
    QTransform hinge;
    hinge.translate(-281,594);
    hinge.rotate(angle);
    QPointF grip=hinge.map(QPointF(84,-162));
    if(lift>0){
        p.save();
        p.translate(-281,594);
        p.scale(lift,lift);
        p.translate(281,-594);
        guard(p,angle,bolt);
        p.restore();
    }
    QPointF home(-287-26*pop,592+9*sigh-33*pop);
    QPointF hand=home+(grip-home)*(lift*(1-ease(29.82,30.46,t)));
    sleeve(p,{-357-19*pop,584-34*pop},hand,47);
    p.save();
    p.translate(hand);
    p.scale(2,2);
    glove(p,{0,0},angle*.24);
    p.restore();
    if(flinch>0){
        for(int i=0;i<5;i++){
            QPointF a(64,420);
            QPointF v(std::cos(-1.5+i*.45),std::sin(-1.5+i*.45));
            line(p,gold,7*flinch);
            p.drawLine(a+v*28,a+v*(29+flinch*59));
        }
    }

    double release=ease(34.89,35.69,t);
    QPointF spare=cheek+QPointF(-27-160*pull-71*release-25*pop,-9-82*pull-52*release-14*pop);
    QPointF finger=head+QPointF(-138,179);
    finger+=(QPointF(-21,421)-finger)*reach;
    finger+=(spare+QPointF(-48+179*release,25+38*pull+7*release)-finger)*fish;
    QPointF shoulder=head+QPointF(-94,160);
    QPointF elbow=(shoulder+finger)*.5+QPointF(0,127-51*fish);
    curve(p,shoulder,elbow,finger,ink,67);
    curve(p,shoulder,elbow,finger,pebkac_art::fur,51);
    curve(p,shoulder,elbow,finger+QPointF(0,7),QColor(255,190,108),20);
    if(pull>0){
        p.save();
        if(t<35.36)p.setClipRect(QRectF(bounds.left(),171,cheek.x()-bounds.left()-66*swell,447));
        p.translate(spare);
        p.rotate(-86*(1-release)+8*tug+12*pop);
        double size=.28+.375*pull;
        p.scale(size,size);
        layer8_art::button(p,0);
        p.restore();
        if(surprised){
            p.save();
            p.setClipRect(QRectF(-242,199,417,209));
            sparkles(p,spare+QPointF(0,8),138,t);
            p.restore();
        }
    }
    p.save();
    p.translate(finger);
    p.scale(1.61,1.61);
    pebkac_art::paw(p,{0,0},8-29*reach-39*fish);
    p.restore();
}
#endif
