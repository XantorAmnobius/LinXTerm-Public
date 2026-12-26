#ifndef LINXTERM_CODE_SCENE_H
#define LINXTERM_CODE_SCENE_H

#include <QFontDatabase>
#include <QImage>
#include <QPainter>
#include <QVector>
#include <algorithm>
#include <cmath>

// All glyphs come from this alphabet. Only colour and contrast are sampled
// from a tile of the window, never terminal buffers or text from controls.
class CodeScene {
public:
    bool empty() const { return source.isNull(); }
    double duration() const { return collapse ? 14. : 16.; }
    double stillTime() const { return collapse ? 3.65 : 7.; }
    double lastRipple() const { return waves.isEmpty() ? -1. : waves.last().at; }

    void prepare(const QImage &picture, bool fallingApart) {
        collapse = fallingApart;
        source = picture.convertToFormat(QImage::Format_RGB32);
        w = source.width();
        h = source.height();
        output = QImage(source.size(), QImage::Format_RGB32);
        unit = std::clamp(h / 810., .67, 1.25);
        makeGlyphs();
        makeCells();
        QPainter p(&output);
        QLinearGradient dusk(0, 0, 0, h);
        dusk.setColorAt(0, collapse ? "#08091d" : "#00080c");
        dusk.setColorAt(.7, collapse ? "#0a142b" : "#011612");
        dusk.setColorAt(1, collapse ? "#11294a" : "#00100d");
        p.fillRect(output.rect(), dusk);
        for (int i = 0; i < 24; ++i)
            light(p, hash(500 + i) * w, hash(i) * h, w * (.01 + .09 * hash(i + 22)),
                  h * .8, .08 * hash(10 + i));
        p.end();
        background = output.copy();
    }

    void touch(double x, double y, double t) {
        if (collapse || (!waves.isEmpty() && t - waves.last().at < .11)) return;
        if (waves.size() >= 8) waves.removeFirst();
        waves.push_back({x * w, y * h, t});
    }

    const QImage &frame(double seconds) {
        if (seconds <= 0 || seconds >= duration()) return source;
        QPainter p(&output);
        p.drawImage(0, 0, background);
        if (collapse) {
            // Evaluate the same trajectories in reverse, including both bounces.
            avalanche(p, std::min(seconds, duration() - seconds));
        } else {
            rain(p, seconds);
        }
        return output;
    }

private:
    struct Wave { double x, y, at; };
    struct Cell {
        QRect home;
        int glyph, ink;
        double release, x, y, flight, spin, drift;
    };
    int w = 0, h = 0;
    double unit = 1;
    bool collapse = false;
    QImage source, output, background, halo;
    QVector<Wave> waves;
    QVector<Cell> cells;
    // Three sizes, five ink colours, one row per colour in each atlas.
    struct Atlas { int width, height; QImage image; };
    Atlas fonts[3];
    static constexpr char alphabet[] = "0123456789ABCDEFZXYWVNTRKLMJPQabcdfhkxztv=+-*&%$?!:<>[]{}#@";
    static constexpr int count = sizeof(alphabet) - 1;

    static double hash(int index) {
        quint32 n = quint32(index) * 2654435761u;
        n = (n ^ (n >> 16)) * 2246822519u;
        return (n ^ (n >> 13)) / 4294967296.;
    }

    static double ramp(double from, double to, double t) {
        const double z = std::clamp((t - from) / (to - from), 0., 1.);
        return z * z * (3 - 2 * z);
    }

    void makeGlyphs() {
        const QColor colors[] = {collapse ? "#60daff" : "#28fa91",
                                 collapse ? "#838dff" : "#0ab77b",
                                 collapse ? "#ffc468" : "#5affce",
                                 "#efffff", collapse ? "#ba9cff" : "#00e8ac"};
        QFont font = QFontDatabase::systemFont(QFontDatabase::FixedFont);
        for (int layer = 0; layer < 3; ++layer) {
            const int size = qRound((layer == 0 ? 10 : layer == 1 ? 15 : 21) * unit);
            font.setPixelSize(size);
            font.setBold(layer == 2);
            auto &a = fonts[layer];
            a.width = size + 2;
            a.height = size + 6;
            a.image = QImage(a.width * count, a.height * 5, QImage::Format_ARGB32_Premultiplied);
            a.image.fill(Qt::transparent);
            QPainter p(&a.image);
            p.setFont(font);
            for (int row = 0; row < 5; ++row) {
                p.setPen(colors[row]);
                for (int i = 0; i < count; ++i)
                    p.drawText(QRect(i * a.width, row * a.height, a.width, a.height),
                               Qt::AlignCenter, QString(QChar::fromLatin1(alphabet[i])));
            }
        }
        halo = QImage(96, 96, QImage::Format_ARGB32_Premultiplied);
        QPainter glow(&halo);
        glow.setCompositionMode(QPainter::CompositionMode_Source);
        QRadialGradient g(48, 48, 48);
        const QColor color = collapse ? "#3db9ff" : "#12ff95";
        g.setColorAt(0, color);
        auto dim = color;
        dim.setAlpha(56);
        g.setColorAt(.43, dim);
        dim.setAlpha(0);
        g.setColorAt(1, dim);
        glow.fillRect(halo.rect(), g);
    }

    void light(QPainter &p, double x, double y, double rx, double ry, double alpha) const {
        p.setOpacity(alpha);
        p.drawImage(QRect(qRound(x - rx), qRound(y - ry), qRound(2 * rx), qRound(2 * ry)), halo);
    }

    void letter(QPainter &p, int layer, int glyph, int color, double x, double y, double alpha) const {
        const auto &a = fonts[layer];
        p.setOpacity(alpha);
        p.drawImage(QPoint(qRound(x) - a.width / 2, qRound(y) - a.height / 2), a.image,
                    QRect(glyph * a.width, color * a.height, a.width, a.height));
    }

    void makeCells() {
        const int dx = qRound(12 * unit), dy = qRound(17 * unit);
        for (int y = 0; y < h; y += dy) {
            for (int x = 0; x < w; x += dx) {
                const QRect home(x, y, std::min(w - x, dx), std::min(h - y, dy));
                int lo = 255, hi = 0;
                for (int v = y; v < y + home.height(); ++v) {
                    const auto *pixels = reinterpret_cast<const QRgb *>(source.constScanLine(v));
                    for (int u = x; u < x + home.width(); ++u) {
                        const int value = qGray(pixels[u]);
                        lo = std::min(lo, value);
                        hi = std::max(hi, value);
                    }
                }
                const int seed = 13 * int(cells.size()) + 1;
                const double u = double(x) / w, v = double(y) / h;
                const int ink = hi - lo > 100 ? 2 : hi - lo > 40 ? 3 : hi < 95 ? 4 : hash(seed) < .33 ? 1 : 0;
                const double wave = .32 * std::sin(17 * u + 3 * v) + .16 * std::sin(47 * u - v);
                const double release = collapse
                    ? .65 + 3.42 * (1 - v) + wave + .46 * hash(seed + 2)
                    : .16 + 2.65 * v + .53 * hash(x) + .31 * hash(seed + 2) + .22 * std::sin(22 * u);
                // Pack two rows side by side as the falling letters shrink into
                // a bank of loose type. A wavy crest gives the pile some depth.
                const double tx = std::min(w - 1., x + dx * ((y / dy) % 2 ? .75 : .25)
                                                       + (hash(seed + 4) - .5) * 3);
                const double depth = .30 + .062 * std::sin(13 * u) + .035 * std::sin(28 * u + .6)
                                     + .018 * std::sin(51 * u);
                const double ty = h - (h - y) * depth - 3 * unit + (hash(seed + 5) - .5) * 4;
                const double flight = std::sqrt(std::max(0., ty - home.center().y()) / (.53 * h));
                cells.push_back({home, int(hash(seed + 1) * count), ink, std::max(.08, release),
                                 tx, ty, flight, 540 * (hash(seed + 6) - .5),
                                 (.115 * std::sin(10 * v + 8 * u) + .17 * (hash(seed + 8) - .5)) * h
                                     * ramp(0, .19 * h, std::min(x, w - x))});
            }
        }
    }

    // A widening ring pushes glyphs away from the pointer. Use the strongest
    // wave at each glyph so a fast sweep cannot send it off the screen.
    double scatter(double &x, double &y, double seconds) const {
        double power = 0, dx = 0, dy = 0;
        for (const auto &wave : waves) {
            const double age = seconds - wave.at;
            if (age < 0 || age >= 1.1) continue;
            const double a = x - wave.x, b = y - wave.y;
            const double r = std::sqrt(a * a + b * b + 1);
            const double distance = std::abs(r / h - .38 * age);
            const double strength = (1 - ramp(0, .084, distance)) * (1 - ramp(.08, 1.1, age));
            if (strength > power) {
                power = strength;
                dx = a / r;
                dy = b / r;
            }
        }
        x += dx * power * .086 * h;
        y += dy * power * .086 * h;
        return power;
    }

    void rain(QPainter &p, double seconds) const {
        const double t = std::min(seconds, duration() - seconds);
        const double brightness = ramp(0, 2.2, t);
        for (int layer = 0; layer < 3; ++layer) {
            const double step = (layer == 0 ? 12 : layer == 1 ? 17 : 24) * unit;
            const double spacing = step * (layer == 2 ? 1.58 : .82);
            const double alpha = (layer == 0 ? .38 : layer == 1 ? .87 : 1.) * brightness;
            for (int col = 0; col * spacing < w; ++col) {
                const int seed = 113 * col + 4719 * layer + 9;
                const double x0 = (col + hash(seed) * .8) * spacing;
                const int length = 10 + int(hash(seed + 2) * 23);
                const double cycle = h + (length + 6) * step;
                const double speed = h * (.14 + .13 * layer + .26 * hash(seed + 3));
                const double pos = std::fmod(seconds * speed + cycle * hash(seed + 1), cycle);
                const double head = std::floor(pos / step) * step;
                if (layer > 0)
                    light(p, x0, head - length * step * .28, step * 1.24, length * step * .53, alpha * .16);
                for (int j = 0; j < length; ++j) {
                    double x = x0, y = head - j * step;
                    if (y < -step || y > h + step) continue;
                    const int k = seed + qRound(y / step) * 7;
                    const double force = scatter(x, y, seconds);
                    const double tail = 1. - double(j) / length;
                    const double energy = j == 0 ? 1. : tail * tail * (.52 + .48 * hash(k));
                    const int glyph = int(count * hash(k + 647 * int(seconds * (1 + hash(k + 1) * 6))));
                    const int color = !j || force > .55 ? 3 : j < 3 ? 2 : layer == 0 ? 1 : col % 7 ? 0 : 4;
                    if (!j || force > .4)
                        light(p, x, y, 1.8 * step, 2.3 * step, alpha * .57);
                    letter(p, layer, glyph, color, x, y, std::min(1., alpha * energy + .7 * force));
                }
            }
        }
        // Each cell of the picture briefly becomes a radiant glyph on its
        // way into the streams. The original pixels return in reverse order.
        for (const auto &cell : cells) {
            const double age = t - cell.release;
            if (age > .55) continue;
            if (age < .16) {
                p.setOpacity(1 - ramp(0, .16, age));
                p.drawImage(cell.home.topLeft(), source, cell.home);
            }
            if (age > 0) {
                const double x = cell.home.center().x(), y = cell.home.center().y() + 113 * age * age;
                const double a = ramp(0, .08, age) * (1 - ramp(.13, .55, age));
                if (cell.ink == 2) light(p, x, y, 26 * unit, 34 * unit, a * .54);
                letter(p, 1, cell.glyph, cell.ink > 1 ? 3 : 0, x, y, a);
            }
        }
    }

    void avalanche(QPainter &p, double t) const {
        light(p, .5 * w, .9 * h, .8 * w, .7 * h, .28 * ramp(0, 6, t));
        // Draw intact tiles first so a tumbling letter can cross its neighbours.
        for (const auto &cell : cells) {
            if (t > cell.release) continue;
            p.setOpacity(1);
            p.drawImage(cell.home.topLeft(), source, cell.home);
        }
        for (const auto &cell : cells) {
            const double age = t - cell.release;
            if (age <= 0) continue;
            const double fall = std::max(.06, cell.flight);
            const double f = std::min(1., age / fall);
            const double lift = 4 * f * (1 - f);
            const double startX = cell.home.center().x(), startY = cell.home.center().y();
            const double x = startX + (cell.x - startX) * f + lift * cell.drift * fall * ramp(0, .38, age);
            double y = startY + (cell.y - startY) * f * f;
            // A rebound retains a quarter of the incoming velocity. The second
            // bounce loses the same fraction again, then the character rests.
            const double after = age / fall - 1;
            if (after > 0 && after < .625) {
                const double dt = after < .5 ? after : after - .5;
                y -= (cell.y - startY) * dt * ((after < .5 ? .5 : .125) - dt);
            }
            const double set = ramp(.81, 1.4, age / fall);
            const double bright = 1 - ramp(.03, .29, age);
            const double impact = 1 - ramp(0, .15, std::abs(age - fall));
            const bool accent = cell.ink == 2 || cell.ink == 3;
            if (bright > 0 || impact > 0)
                light(p, x, y, 24 * unit, 22 * unit, .39 * bright + .55 * impact);
            if (age < .19) {
                p.setOpacity(1 - ramp(.01, .19, age));
                p.drawImage(QPoint(qRound(x) - (cell.home.width() - 1) / 2,
                                   qRound(y) - (cell.home.height() - 1) / 2), source, cell.home);
            }
            // At the turn, a pulse sweeps through the bank of type, then
            // contracts before the first characters spring back into place.
            const double beat = 1 - ramp(0, .21, std::abs(t - 7 + .9 * startY / h));
            if (beat > 0 && accent) light(p, x, y, 22 * unit, 55 * unit, .32 * beat);
            const int ink = bright > .45 || impact > .6 || beat > .76 ? 3 : cell.ink;
            const double alpha = ramp(0, .08, age) * (1 - (accent ? .24 : .57) * set);
            if (set < 1) {
                if (accent && f < 1) light(p, x, y - 10 * f, 13 * unit, 40 * f * unit, .48);
                p.save();
                p.translate(x, y);
                p.rotate(lift * cell.spin);
                const double scale = 1 - .36 * set;
                p.scale(scale, scale);
                letter(p, 1, cell.glyph, ink, 0, 0, alpha);
                p.restore();
            } else {
                letter(p, 0, cell.glyph, ink, x, y, std::min(1., alpha + .46 * beat));
            }
        }
    }
};

#endif
