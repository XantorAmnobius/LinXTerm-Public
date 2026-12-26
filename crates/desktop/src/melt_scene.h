#ifndef LINXTERM_MELT_SCENE_H
#define LINXTERM_MELT_SCENE_H

#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QVariantMap>
#include <algorithm>
#include <cmath>

// A sheet suspended above a pool. Its lower edge recedes as material drains,
// while the heavier top sags and falls. The return grows from the pool upward,
// leaving the original pixels in place behind the solidification front.
class MeltScene {
public:
    bool empty() const { return source.isNull(); }
    double warmup() const { return steel ? 5.0 : 1.0; }
    double duration() const { return warmup() + 14.0; }

    void prepare(const QImage &picture, bool metal, const QVariantMap &rails, QSize host) {
        steel = metal;
        source = picture.convertToFormat(QImage::Format_RGB32);
        w = source.width();
        h = source.height();
        unit = std::clamp(h / 850., .55, 1.25);
        output = QImage(source.size(), QImage::Format_RGB32);
        skin = QImage(source.size(), QImage::Format_RGB32);
        edge.resize(w);
        if (steel) prepareHeat(rails, host);
    }

    void touch(double x, double y, double t) {
        if (t > warmup() + 6) return;
        // Keep the warmth at the last few points the mouse actually visited.
        if (!trail.isEmpty() && t - trail.last().at < .06) return;
        if (trail.size() == 16) trail.removeFirst();
        trail.push_back({x * w, y * h, t});
    }

    const QImage &frame(double seconds) {
        if (seconds <= 0 || seconds >= duration()) return source;
        const double t = seconds - warmup();
        const double flow = ramp(0, 6, t);
        const double cooling = ramp(6.1, 9.1, t);
        const double rise = ramp(7.6, 13.7, t);
        const double level = flow * (1 - rise);
        const double heat = ramp(0, warmup(), seconds) * (1 - cooling);
        const double pool = h * (1.01 - .32 * level);
        QPainter p(&output);
        p.setRenderHint(QPainter::Antialiasing);
        backdrop(p, seconds, level, heat, pool);
        if (t < 6) {
            prepareSkin(seconds, heat);
            sheet(p, t, flow);
            if (t > 0) drops(p, t, pool);
        }
        if (level > 0) bath(p, seconds, level, heat, pool);
        if (steel && heat > 0) sparks(p, seconds, heat);
        if (rise > 0) rebuild(p, t, rise);
        return output;
    }

private:
    struct Touch { double x, y, at; };
    QVector<Touch> trail;
    QImage source, output, skin, temperature;
    QVector<double> edge;
    int w = 0, h = 0;
    double unit = 1;
    bool steel = false;

    static double ramp(double a, double b, double x) {
        const double v = std::clamp((x - a) / (b - a), 0., 1.);
        return v * v * (3 - 2 * v);
    }
    static double sq(double v) { return v * v; }
    static double hash(int i) {
        const double v = std::sin(83.13 * i + 31.21) * 40937.47;
        return v - std::floor(v);
    }
    static QColor fade(QColor color, double opacity) {
        color.setAlphaF(std::clamp(opacity, 0., 1.));
        return color;
    }
    static QColor iron(double v) {
        // Black iron, deep cherry, orange, yellow, then an almost white core.
        return QColor::fromRgbF(ramp(-.07, .62, v), ramp(.35, 1.03, v), ramp(.74, 1.14, v));
    }
    static void glow(QPainter &p, QPointF centre, double rx, double ry, QColor color) {
        p.save();
        p.translate(centre);
        p.scale(rx, ry);
        QRadialGradient g(0, 0, 1);
        g.setColorAt(0, color);
        g.setColorAt(.48, fade(color, color.alphaF() * .34));
        g.setColorAt(1, fade(color, 0));
        p.fillRect(QRectF(-1, -1, 2, 2), g);
        p.restore();
    }

    // Store the heat distribution once. Changing its small palette gives us a
    // smooth warm-up on both the Qt software and hardware backends.
    void prepareHeat(const QVariantMap &rails, QSize host) {
        const auto bars = [this](int size, int logical, const QVariantList &lines) {
            QVector<double> values(size);
            for (const auto &line : lines) {
                const double at = line.toDouble() * size / logical;
                for (int i = 0; i < size; ++i) {
                    const double d = std::abs(i - at) / unit;
                    values[i] = std::max(values[i], .36 * std::exp(-d / 2.4) + .34 * std::exp(-d / 23));
                }
            }
            return values;
        };
        const auto rows = bars(h, host.height(), rails.value("rows").toList());
        const auto cols = bars(w, host.width(), rails.value("columns").toList());
        temperature = QImage(w, h, QImage::Format_Indexed8);
        // The central hot spot spreads through borders and the outlines of
        // actual controls. Text is sampled as pixels only.
        for (int y = 0; y < h; ++y) {
            auto *row = temperature.scanLine(y);
            const auto *here = reinterpret_cast<const QRgb *>(source.constScanLine(y));
            const auto *above = reinterpret_cast<const QRgb *>(source.constScanLine(std::max(0, y - 2)));
            for (int x = 0; x < w; ++x) {
                const int light = qGray(here[x]);
                const int contrast = std::max(std::abs(light - qGray(above[x])),
                                              std::abs(light - qGray(here[std::max(x - 2, 0)])));
                const double r = sq((x - .56 * w) / h) + sq(double(y) / h - .36);
                const double core = .48 / (1 + 110 * r) + .39 / (1 + 11 * r);
                const double rail = std::max(cols[x], rows[y]);
                row[x] = uchar(255 * std::min(1., .06 + core + rail + .27 * contrast / 255.));
            }
        }
    }

    void prepareSkin(double seconds, double heat) {
        QPainter p(&skin);
        p.drawImage(0, 0, source);
        if (steel) {
            p.fillRect(skin.rect(), QColor(18, 5, 9, int(155 * heat)));
            QVector<QRgb> colors(256);
            for (int i = 0; i < 256; ++i) {
                const double v = i / 255.;
                const double k = v * (.57 + .4 * heat) + .51 * heat - .31;
                colors[i] = fade(iron(k), ramp(0, 1.4, seconds) * (.24 + .75 * ramp(0, .83, k))).rgba();
            }
            temperature.setColorTable(colors);
            p.drawImage(0, 0, temperature);
            glow(p, QPointF(.56 * w, .36 * h), .19 * h, .18 * h,
                 fade(iron(.37 + .74 * heat), ramp(.5, 2, seconds) * (.63 + .07 * std::sin(seconds * 6))));
        } else {
            QLinearGradient wash(0, 0, 0, h);
            wash.setColorAt(0, QColor(35, 143, 196, int(26 * heat)));
            wash.setColorAt(1, QColor(45, 206, 213, int(60 * heat)));
            p.fillRect(skin.rect(), wash);
        }
        for (const auto &point : trail) {
            const double strength = 1 - ramp(.1, 1.35, seconds - point.at);
            if (strength <= 0) continue;
            glow(p, QPointF(point.x, point.y), .16 * h, .16 * h,
                 fade(steel ? QColor("#ff4500") : QColor("#50f6ff"), .44 * strength));
            glow(p, QPointF(point.x, point.y), .055 * h, .055 * h,
                 fade(steel ? QColor("#fff092") : QColor("#e2ffff"), .8 * strength));
        }
    }

    void backdrop(QPainter &p, double seconds, double level, double heat, double pool) const {
        p.fillRect(output.rect(), steel ? QColor("#10090e") : QColor("#041321"));
        const QColor light = steel ? iron(.18 + .47 * heat) : QColor("#197aa5");
        glow(p, QPointF(w * .54, pool), w * .91, h, fade(light, .85));
        // Reflected light above the surface, interrupted by darker gaps.
        for (int i = 0; i < 14 && level > 0; ++i) {
            const double s = .5 + .5 * std::sin(seconds * 1.7 + 6 * i);
            glow(p, QPointF((i + s) * w / 14, pool), w * .14, (.18 + s * .3) * h,
                 fade(light.lighter(155), .34 * level));
        }
    }

    // A narrow specular line, a translucent lip and a broad glow. Both sides
    // of a moving edge use the same profile, including the returning front.
    void rim(QPainter &p, const QPainterPath &path, double intensity, bool hot) const {
        if (intensity <= 0) return;
        const QColor light = hot ? QColor("#ff5408") : QColor("#42d9f5");
        const QColor white = hot ? QColor("#fff4a0") : QColor("#e1ffff");
        // Warp a luminous strip along each straight segment. Repeated wide
        // strokes with round joins are expensive on a full window.
        QImage strip(1, 61, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < strip.height(); ++y) {
            const int d = std::abs(y - 30);
            const double a = std::exp(-d * .26) * 1.14 + .21 * std::exp(-d * .08) - .02;
            strip.setPixel(0, y, qPremultiply(fade(d == 0 ? white : light,
                                                 intensity * std::min(1., a)).rgba()));
        }
        p.setRenderHint(QPainter::Antialiasing, false);
        auto start = path.elementAt(0);
        for (int i = 1; i < path.elementCount(); ++i) {
            const auto end = path.elementAt(i);
            if (end.x <= start.x) continue;
            const double slope = (end.y - start.y) / (end.x - start.x);
            const double radius = unit * 30 * std::sqrt(1 + std::min(6., sq(slope)));
            for (int x = int(start.x); x < end.x; ++x) {
                const double y = start.y + (x - start.x) * slope;
                p.drawImage(QRect(x, qRound(y - radius), 1, qRound(2 * radius)), strip);
            }
            start = end;
        }
        p.setRenderHint(QPainter::Antialiasing);
    }

    void sheet(QPainter &p, double t, double flow) {
        if (t <= 0) {
            p.drawImage(0, 0, skin);
            return;
        }
        // At each x the sheet stretches from its own sagging top down to the
        // dripping edge. Neighbouring samples share a continuous displacement.
        const double release = ramp(0, 1.3, t);
        const double fall = ramp(3.35, 6, t);
        const double slack = release * (1 - fall);
        QPainterPath lower, upper;
        p.setRenderHint(QPainter::Antialiasing, false);
        for (int x = 0; x < w; ++x) {
            const double u = x / unit;
            const double bend = .04 * std::sin(.014 * u + .72 * t)
                              + .017 * std::sin(.039 * u - .46 * t)
                              + .007 * std::sin(.089 * u + t);
            double hurry = 0;
            for (const auto &point : trail) {
                const double strength = 1 - ramp(.4, 2.5, t + warmup() - point.at);
                hurry = std::max(hurry, strength / (1 + sq((x - point.x) / (.07 * h))));
            }
            const double centre = 1 / (1 + sq((x - .56 * w) / (.25 * h)));
            const double drain = .59 * ramp(0, 5.3, t) + slack * (.18 * centre + .23 * hurry);
            const double strand = std::pow(.5 + .5 * std::sin(.055 * u + 1.5 * std::sin(.021 * u)), 5);
            const double a = h * (.08 * flow + .98 * fall + slack * (.078 + bend + .086 * hurry));
            const double b = h * (1 - drain + .85 * fall + slack * (bend + .12 * strand));
            edge[x] = std::max(a + 1, b);
            const int y0 = qRound(a), y1 = qRound(edge[x]);
            const double stretch = 1 + slack * (.12 + 1.4 * bend + .28 * strand + .4 * hurry);
            const int fromX = std::clamp(qRound(x + slack * unit * 4 * std::sin(.049 * u + t)), 0, w - 1);
            const int height = y1 - y0;
            p.drawImage(QRect(x, y0, 1, height), skin,
                        QRect(fromX, 0, 1, std::clamp(qRound(height / stretch), 1, h)));
            if (x == 0) {
                upper.moveTo(0, a);
                lower.moveTo(0, b);
            } else if (x % 3 == 0 || x == w - 1) {
                upper.lineTo(x, a);
                lower.lineTo(x, b);
            }
        }
        p.setRenderHint(QPainter::Antialiasing);
        rim(p, upper, release * .74, steel);
        rim(p, lower, release, steel);
    }

    void drops(QPainter &p, double t, double pool) const {
        const double weight = ramp(.06, 1, t) * (1 - ramp(4.6, 5.8, t));
        if (weight <= 0) return;
        for (int i = 0; i < 46; ++i) {
            const int x = std::min(w - 1, int(w * (i + hash(i)) / 46));
            const double start = edge[x] - 5 * unit;
            if (start > pool) continue;
            const double cycle = std::fmod(t * (.52 + .47 * hash(80 + i)) + hash(140 + i), 1.);
            const double size = weight * unit * (3 + 13 * hash(200 + i));
            const double grow = ramp(0, .55, cycle);
            const double detach = ramp(.46, .58, cycle);
            const double reach = size * (3 + 7 * hash(300 + i)) * grow;
            const double stem = (1 - ramp(.51, .69, cycle)) * reach;
            const double flight = std::max(0., cycle - .54);
            const double y = start + reach + 3.75 * h * sq(flight);
            const double r = size * (.23 + grow * .77);
            QLinearGradient shine(x - r, 0, x + r, 0);
            shine.setColorAt(0, steel ? "#ab2104" : "#0a6496");
            shine.setColorAt(.28, steel ? "#fff6ad" : "#eaffff");
            shine.setColorAt(.52, steel ? "#ffb110" : "#60ddeb");
            shine.setColorAt(.85, steel ? "#fe5200" : "#1987ae");
            shine.setColorAt(1, steel ? "#fff7ad" : "#a3f5ff");
            // A rounded bead feeds each strand, even on a steep part of the lip.
            QLinearGradient neckLight(x - r, 0, x + r, 0);
            neckLight.setColorAt(0, steel ? "#ff5a04" : "#27b3d0");
            neckLight.setColorAt(.42, steel ? "#ffdb60" : "#beffff");
            neckLight.setColorAt(1, steel ? "#fc4700" : "#188fbc");
            p.setPen(Qt::NoPen);
            p.setBrush(neckLight);
            if (stem > 0) {
                // Surface tension draws in the neck, then lets the end fall.
                const double neck = r * (.42 - .37 * detach);
                QPainterPath neckPath;
                neckPath.moveTo(x - r, start + r);
                neckPath.cubicTo(x - neck, start + r * 2, x - neck, start + stem * .77, x - neck, start + stem);
                neckPath.quadTo(x, start + stem + r, x + neck, start + stem);
                neckPath.cubicTo(x + neck, start + stem * .77, x + neck, start + r * 2, x + r, start + r);
                neckPath.quadTo(x, start - r, x - r, start + r);
                neckPath.closeSubpath();
                p.drawPath(neckPath);
            }
            if (y < pool + r) {
                if (steel) glow(p, QPointF(x, y), r * 4, r * 5, QColor(255, 81, 0, 158));
                p.setBrush(shine);
                p.drawEllipse(QPointF(x, y), r, r * (1.26 + flight * 2));
                p.setBrush(QColor(255, 255, 230, 210));
                p.drawEllipse(QPointF(x - .36 * r, y - .5 * r), r * .19, r * .31);
            }
        }
    }

    void bath(QPainter &p, double seconds, double level, double heat, double pool) const {
        const bool hot = steel && heat > .18;
        const double wave = level * unit;
        const auto waterline = [wave, seconds, pool, this](double x) {
            const double u = x / unit;
            return pool + wave * (6 * std::sin(.022 * u + 3.4 * seconds)
                    + 4 * std::sin(.048 * u - 2.7 * seconds) + 2 * std::sin(.097 * u + seconds));
        };
        QPainterPath lip;
        lip.moveTo(0, waterline(0));
        for (int x = 3; x < w; x += 3) lip.lineTo(x, waterline(x));
        lip.lineTo(w, waterline(w));
        QPainterPath area = lip;
        area.lineTo(w, h);
        area.lineTo(0, h);
        area.closeSubpath();
        QLinearGradient depth(0, pool, 0, std::max(pool + 1, double(h)));
        if (steel) {
            depth.setColorAt(0, iron(.19 + .73 * heat));
            depth.setColorAt(.18, iron(.19 + .47 * heat));
            depth.setColorAt(.68, iron(.08 + .48 * heat));
            depth.setColorAt(1, iron(.03 + .25 * heat));
        } else {
            depth.setColorAt(0, "#6addf0");
            depth.setColorAt(.25, "#137598");
            depth.setColorAt(.84, "#093559");
            depth.setColorAt(1, "#157597");
        }
        p.fillPath(area, depth);
        p.save();
        p.setClipPath(area);
        if (steel && heat < 1) {
            QLinearGradient cooled(0, pool, 0, h);
            cooled.setColorAt(0, fade(QColor("#acbec9"), 1 - heat));
            cooled.setColorAt(.22, fade(QColor("#556579"), 1 - heat));
            cooled.setColorAt(.62, fade(QColor("#26303d"), 1 - heat));
            cooled.setColorAt(1, fade(QColor("#10131b"), 1 - heat));
            p.fillRect(output.rect(), cooled);
        }
        // Thin reflected bands stretch and drift across the liquid. Cooling
        // iron loses its incandescence before the interface rises back out.
        const double motion = steel ? .35 + .65 * heat : 1.;
        for (int i = 0; i < 380; ++i) {
            const double d = sq(hash(i + 14));
            const double liquidTime = steel ? std::min(seconds, warmup() + 9.1) : seconds;
            const double x = w * hash(i + 54) + wave * 33 * std::sin(liquidTime * 2 + i);
            const double y = pool + (h - pool) * d + wave * 9 * std::sin(i + liquidTime * 3);
            const double span = (6 + 76 * hash(i + 250)) * (.5 + d) * unit;
            const double a = motion * (.3 + .27 * std::sin(i * 7 + 4 * liquidTime));
            const QColor c = i % 3 == 0 ? QColor("#071021") : hot ? iron(.42 + heat * .55) : QColor("#92edff");
            glow(p, QPointF(x, y), span, (2 + 8 * d) * unit, fade(c, a));
        }
        p.restore();
        rim(p, lip, std::min(1., 8 * level) * motion, hot);
    }

    void sparks(QPainter &p, double seconds, double heat) const {
        const double activity = ramp(1.4, 4.5, seconds) * heat;
        if (activity <= 0) return;
        for (int i = 0; i < 95; ++i) {
            const double life = std::fmod(seconds * (.32 + hash(i) * .44) + hash(i + 72), 1.);
            const double x = w * hash(i + 121) + 23 * unit * std::sin(seconds * 2 + i);
            const double y = h * (.98 - .8 * life);
            const double a = activity * std::sin(3.14159 * life);
            glow(p, QPointF(x, y), 7 * unit, 10 * unit, fade(QColor("#ff5f00"), a));
            p.setPen(QPen(fade(QColor("#ffeb87"), a), 1.9 * unit));
            p.drawLine(QPointF(x, y), QPointF(x + unit * 1.4, y - unit * (2 + hash(i + 19) * 6)));
        }
    }

    void rebuild(QPainter &p, double t, double rise) const {
        const double strength = ramp(7.6, 8.4, t) * (1 - ramp(12.8, 13.7, t));
        QPainterPath front;
        const double y = h * (1 - 1.07 * rise);
        const auto line = [=](double x) {
            return y + strength * (29 * std::sin(.016 * x + .57 * t)
                + 11 * std::sin(.046 * x - .62 * t) + 4 * std::sin(.14 * x));
        };
        front.moveTo(0, line(0));
        for (int x = 3; x < w; x += 3) front.lineTo(x, line(x));
        front.lineTo(w, line(w));
        // Small glints on the cooling surface catch the light as it sets.
        for (int i = 0; i < 88 && strength > 0; ++i) {
            const double x = w * hash(i + 38);
            const double pulse = std::pow(.5 + .5 * std::sin(t * 5 + i * 23.), 4);
            const double scale = (4 + 15 * hash(i)) * unit;
            const QPointF at(x, line(x));
            const QColor light = fade(QColor("#bafaff"), pulse * strength);
            glow(p, at, scale * 3, scale * .5, light);
            glow(p, at, scale * .3, scale * 1.8, light);
        }
        auto solid = front;
        solid.lineTo(w, h);
        solid.lineTo(0, h);
        solid.closeSubpath();
        p.save();
        p.setClipPath(solid);
        p.drawImage(0, 0, source);
        QLinearGradient temper(0, y - 28, 0, y + .23 * h);
        temper.setColorAt(0, fade(QColor("#b8f5ff"), strength));
        temper.setColorAt(.4, fade(QColor("#5285ac"), .32 * strength));
        temper.setColorAt(1, QColor(48, 121, 180, 0));
        p.fillRect(output.rect(), temper);
        p.restore();
        rim(p, front, strength, false);
    }
};
#endif
