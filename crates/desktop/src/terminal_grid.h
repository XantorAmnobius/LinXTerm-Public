#ifndef LINXTERM_TERMINAL_GRID_H
#define LINXTERM_TERMINAL_GRID_H
#include <QAccessible>
#include <QAccessibleObject>
#include <QColor>
#include <QElapsedTimer>
#include <QFont>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMouseEvent>
#include <QPainter>
#include <QQuickPaintedItem>
#include <QQuickWindow>
#include <QStyleHints>
#include <QTimer>
#include <QTextBoundaryFinder>
#include <QVector>
#include <QtQml>
#include <cmath>

// The terminal's screen, drawn cell by cell on a fixed grid: every character starts at its own
// column, and a wide one takes two, whatever the font's own widths are. It offers the parts of a
// read-only TextEdit the terminal pane uses (text positions, selection, getText, positionAt), so
// selection, copying and find work as before, and it takes text from input methods (IME).
class TerminalGrid : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QString cells READ cells WRITE setCells NOTIFY cellsChanged)
    Q_PROPERTY(QFont font READ font WRITE setFont NOTIFY fontChanged)
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorsChanged)
    Q_PROPERTY(QColor selectionColor READ selectionColor WRITE setSelectionColor NOTIFY colorsChanged)
    Q_PROPERTY(QColor selectedTextColor READ selectedTextColor WRITE setSelectedTextColor NOTIFY colorsChanged)
    Q_PROPERTY(qreal cellWidth READ cellWidth NOTIFY metricsChanged)
    Q_PROPERTY(qreal cellHeight READ cellHeight NOTIFY metricsChanged)
    Q_PROPERTY(int length READ length NOTIFY cellsChanged)
    Q_PROPERTY(int selectionStart READ selectionStart NOTIFY selectedTextChanged)
    Q_PROPERTY(int selectionEnd READ selectionEnd NOTIFY selectedTextChanged)
    Q_PROPERTY(QString selectedText READ selectedText NOTIFY selectedTextChanged)
    Q_PROPERTY(bool selectByMouse READ selectByMouse WRITE setSelectByMouse NOTIFY selectByMouseChanged)
    Q_PROPERTY(int cursorRow READ cursorRow WRITE setCursorRow NOTIFY cursorChanged)
    Q_PROPERTY(int cursorColumn READ cursorColumn WRITE setCursorColumn NOTIFY cursorChanged)
    Q_PROPERTY(QString preeditText READ preeditText NOTIFY preeditChanged)
    Q_PROPERTY(QString accessibleLabel READ accessibleLabel WRITE setAccessibleLabel NOTIFY accessibleLabelChanged)

public:
    explicit TerminalGrid(QQuickItem* parent = nullptr) : QQuickPaintedItem(parent) {
        setFlag(ItemAcceptsInputMethod, true);
        setFlag(ItemIsFocusScope, false);
        setAcceptedMouseButtons(Qt::LeftButton);
        setAntialiasing(true);
        measure();
        // What a screen reader is told: this item's own accessibility, with its text.
        // Registered before anything asks, so it is used in place of Qt Quick's general one.
        QAccessible::registerAccessibleInterface(new TerminalAccessible(this));
        speakLater.setSingleShot(true);
        speakLater.setInterval(150);
        QObject::connect(&speakLater, &QTimer::timeout, this, [this] { speakPending(); });
    }

    QString cells() const { return source; }
    void setCells(const QString& value) {
        if (value == source)
            return;
        source = value;
        // Only a screen reader needs to know what was there before.
        const bool read = QAccessible::isActive();
        const QStringList before = read ? rowTexts() : QStringList();
        parse();
        emit cellsChanged();
        update();
        if (read)
            readOut(before, rowTexts());
    }
    QFont font() const { return shownFont; }
    void setFont(const QFont& value) {
        if (value == shownFont)
            return;
        shownFont = value;
        measure();
        emit fontChanged();
        update();
    }
    QColor color() const { return ink; }
    void setColor(const QColor& value) { ink = value; emit colorsChanged(); update(); }
    QColor selectionColor() const { return chosenBackground; }
    void setSelectionColor(const QColor& value) { chosenBackground = value; emit colorsChanged(); update(); }
    QColor selectedTextColor() const { return chosenText; }
    void setSelectedTextColor(const QColor& value) { chosenText = value; emit colorsChanged(); update(); }
    qreal cellWidth() const { return widthOfCell; }
    qreal cellHeight() const { return heightOfCell; }
    int length() const { return document.size(); }
    int selectionStart() const { return std::min(anchor, active); }
    int selectionEnd() const { return std::max(anchor, active); }
    QString selectedText() const { return document.mid(selectionStart(), selectionEnd() - selectionStart()); }
    bool selectByMouse() const { return mouseSelects; }
    void setSelectByMouse(bool value) { if (mouseSelects != value) { mouseSelects = value; emit selectByMouseChanged(); } }
    int cursorRow() const { return rowOfCursor; }
    void setCursorRow(int value) { if (value != rowOfCursor) { rowOfCursor = value; emit cursorChanged(); updateInputMethod(); cursorMoved(); } }
    int cursorColumn() const { return columnOfCursor; }
    void setCursorColumn(int value) { if (value != columnOfCursor) { columnOfCursor = value; emit cursorChanged(); updateInputMethod(); cursorMoved(); } }
    QString preeditText() const { return preedit; }
    QString accessibleLabel() const { return label; }
    void setAccessibleLabel(const QString& value) {
        if (value == label)
            return;
        label = value;
        emit accessibleLabelChanged();
        if (QAccessible::isActive()) {
            QAccessibleEvent event(this, QAccessible::NameChanged);
            QAccessible::updateAccessibility(&event);
        }
    }
    /// Characters typed here a moment ago: the terminal echoing them is not read out again, as the
    /// screen reader says typed characters itself.
    Q_INVOKABLE void noteTyped(const QString& text) {
        if (!typedAt.isValid() || typedAt.elapsed() > 1500)
            typed.clear();
        typed += text;
        if (typed.size() > 200)
            typed = typed.right(200);
        typedAt.start();
    }
    /// The text position of the cursor's cell, as a screen reader's caret.
    int cursorOffset() const {
        if (rowOfCursor < 0 || rowOfCursor >= rows.size())
            return int(document.size());
        for (const Glyph& glyph : rows[rowOfCursor])
            if (glyph.column >= columnOfCursor)
                return glyph.offset;
        const auto& line = rows[rowOfCursor];
        return line.isEmpty() ? rowStarts.value(rowOfCursor) : line.last().offset + int(line.last().text.size());
    }
    /// A character's cell, in screen coordinates.
    QRect characterRect(int offset) const {
        if (!window())
            return QRect();
        for (int row = 0; row < rows.size(); row++)
            for (const Glyph& glyph : rows[row])
                if (offset < glyph.offset + glyph.text.size()) {
                    const QRectF cell = mapRectToScene(QRectF(glyph.column * widthOfCell, row * heightOfCell, glyph.width * widthOfCell, heightOfCell));
                    return QRect(window()->mapToGlobal(cell.topLeft().toPoint()), cell.size().toSize());
                }
        return QRect();
    }
    QRect screenRect() const {
        if (!window())
            return QRect();
        const QRectF area = mapRectToScene(QRectF(0, 0, width(), height()));
        return QRect(window()->mapToGlobal(area.topLeft().toPoint()), area.size().toSize());
    }
    const QString& plainText() const { return document; }

    Q_INVOKABLE QString getText(int start, int end) const {
        start = std::clamp(start, 0, int(document.size()));
        end = std::clamp(end, start, int(document.size()));
        return document.mid(start, end - start);
    }
    Q_INVOKABLE void select(int start, int end) {
        anchor = std::clamp(start, 0, int(document.size()));
        active = std::clamp(end, 0, int(document.size()));
        emit selectedTextChanged();
        update();
    }
    Q_INVOKABLE void deselect() {
        if (anchor == active)
            return;
        anchor = active = 0;
        emit selectedTextChanged();
        update();
    }
    /// The text position nearest the point: before a character when left of its middle.
    Q_INVOKABLE int positionAt(qreal x, qreal y) const {
        if (rows.isEmpty())
            return 0;
        const int row = std::clamp(int(std::floor(y / heightOfCell)), 0, int(rows.size()) - 1);
        const auto& line = rows[row];
        for (const Glyph& glyph : line) {
            const qreal left = glyph.column * widthOfCell, right = left + glyph.width * widthOfCell;
            if (x < right)
                return x < (left + right) / 2 ? glyph.offset : glyph.offset + int(glyph.text.size());
        }
        return line.isEmpty() ? rowStarts.value(row) : line.last().offset + int(line.last().text.size());
    }
    /// The grid column a text position starts at, and its row, for the window's own use.
    Q_INVOKABLE QPoint cellOf(int position) const {
        for (int row = 0; row < rows.size(); row++)
            for (const Glyph& glyph : rows[row])
                if (position < glyph.offset + glyph.text.size())
                    return QPoint(glyph.column, row);
        return QPoint(0, std::max(0, int(rows.size()) - 1));
    }

    static QRectF snapped(const QRectF& cell, QPainter* painter) {
        const qreal ratio = painter->device() ? painter->device()->devicePixelRatioF() : 1.0;
        const auto edge = [ratio](qreal value) { return std::round(value * ratio) / ratio; };
        const qreal left = edge(cell.left()), top = edge(cell.top());
        return QRectF(left, top, edge(cell.right()) - left, edge(cell.bottom()) - top);
    }
    void paint(QPainter* painter) override {
        // Shapes on whole pixels need no smoothing; text keeps its own.
        painter->setRenderHint(QPainter::Antialiasing, false);
        const QFontMetricsF metrics(shownFont);
        const int start = selectionStart(), end = selectionEnd();
        for (int row = 0; row < rows.size(); row++) {
            const qreal top = row * heightOfCell;
            for (const Glyph& glyph : rows[row]) {
                const QRectF cell(glyph.column * widthOfCell, top, glyph.width * widthOfCell, heightOfCell);
                const bool chosen = end > start && glyph.offset < end && glyph.offset + glyph.text.size() > start;
                // Backgrounds on whole pixels, each from where the previous one ended, so that a run
                // of coloured cells, such as highlighted text, shows no lines between them.
                const QRectF fill = snapped(cell, painter);
                if (chosen)
                    painter->fillRect(fill, chosenBackground);
                else if (glyph.background.isValid())
                    painter->fillRect(fill, glyph.background);
                if (glyph.text == QLatin1String(" "))
                    continue;
                QFont face = shownFont;
                face.setBold(glyph.style & 1);
                face.setItalic(glyph.style & 2);
                face.setUnderline(glyph.style & 4);
                painter->setFont(face);
                painter->setPen(chosen ? chosenText : (glyph.foreground.isValid() ? glyph.foreground : ink));
                // A glyph wider than its cells is kept to them, so it cannot push or cover the next.
                const qreal advance = QFontMetricsF(face).horizontalAdvance(glyph.text);
                const qreal left = cell.left() + std::max<qreal>(0, (cell.width() - advance) / 2);
                painter->save();
                painter->setClipRect(cell);
                painter->drawText(QPointF(advance > cell.width() ? cell.left() : left, top + metrics.ascent()), glyph.text);
                painter->restore();
            }
        }
        // What an input method is composing, at the cursor, until it is committed.
        if (!preedit.isEmpty()) {
            const QFontMetricsF metrics(shownFont);
            const QRectF box(columnOfCursor * widthOfCell, rowOfCursor * heightOfCell,
                             std::max(widthOfCell, metrics.horizontalAdvance(preedit)), heightOfCell);
            painter->fillRect(box, chosenBackground);
            QFont face = shownFont;
            face.setUnderline(true);
            painter->setFont(face);
            painter->setPen(chosenText);
            painter->drawText(QPointF(box.left(), box.top() + metrics.ascent()), preedit);
        }
    }

    QVariant inputMethodQuery(Qt::InputMethodQuery query) const override {
        switch (query) {
        case Qt::ImEnabled:
            return true;
        case Qt::ImCursorRectangle:
            return QRectF(columnOfCursor * widthOfCell, rowOfCursor * heightOfCell, widthOfCell, heightOfCell);
        case Qt::ImFont:
            return shownFont;
        case Qt::ImHints:
            return int(Qt::ImhNoPredictiveText | Qt::ImhNoAutoUppercase | Qt::ImhPreferLatin);
        case Qt::ImCursorPosition:
        case Qt::ImAnchorPosition:
            return 0;
        case Qt::ImSurroundingText:
        case Qt::ImCurrentSelection:
            return QString();
        default:
            return QQuickPaintedItem::inputMethodQuery(query);
        }
    }

signals:
    void cellsChanged();
    void fontChanged();
    void colorsChanged();
    void metricsChanged();
    void selectedTextChanged();
    void selectByMouseChanged();
    void cursorChanged();
    void preeditChanged();
    void accessibleLabelChanged();
    /// Text an input method committed, to be typed into the terminal.
    void textCommitted(const QString& text);
    void doubleClicked(int position);

protected:
    void inputMethodEvent(QInputMethodEvent* event) override {
        if (!event->commitString().isEmpty())
            emit textCommitted(event->commitString());
        if (preedit != event->preeditString()) {
            preedit = event->preeditString();
            emit preeditChanged();
            update();
        }
        event->accept();
    }
    void mousePressEvent(QMouseEvent* event) override {
        if (!mouseSelects || event->button() != Qt::LeftButton) {
            event->ignore();
            return;
        }
        forceActiveFocus(Qt::MouseFocusReason);
        const int at = positionAt(event->position().x(), event->position().y());
        if (event->modifiers() & Qt::ShiftModifier) {
            active = at;
        } else {
            anchor = active = at;
        }
        dragging = true;
        emit selectedTextChanged();
        update();
        event->accept();
    }
    void mouseMoveEvent(QMouseEvent* event) override {
        if (!dragging)
            return;
        const int at = positionAt(event->position().x(), event->position().y());
        if (at != active) {
            active = at;
            emit selectedTextChanged();
            update();
        }
    }
    void mouseReleaseEvent(QMouseEvent*) override { dragging = false; }
    void mouseDoubleClickEvent(QMouseEvent* event) override {
        if (!mouseSelects || event->button() != Qt::LeftButton)
            return;
        dragging = false;
        emit doubleClicked(positionAt(event->position().x(), event->position().y()));
    }

private:
    struct Glyph {
        QString text;
        int column = 0;
        int width = 1;
        int offset = 0;
        QColor foreground;
        QColor background;
        quint8 style = 0;
    };
    void measure() {
        const QFontMetricsF metrics(shownFont);
        widthOfCell = metrics.horizontalAdvance(QLatin1Char('M'));
        heightOfCell = std::ceil(metrics.height());
        emit metricsChanged();
    }
    // Rows of runs from the core, split into characters, each with its column and text position.
    void parse() {
        rows.clear();
        rowStarts.clear();
        document.clear();
        const QJsonArray lines = QJsonDocument::fromJson(source.toUtf8()).array();
        for (const QJsonValue& line : lines) {
            if (!document.isEmpty())
                document += QLatin1Char('\n');
            rowStarts.append(document.size());
            QVector<Glyph> glyphs;
            int column = 0;
            for (const QJsonValue& value : line.toArray()) {
                const QJsonArray run = value.toArray();
                const QString text = run.at(0).toString();
                const int width = std::max(1, run.at(1).toInt(1));
                const QColor foreground(run.at(2).toString()), background(run.at(3).toString());
                const quint8 style = quint8(run.at(4).toInt());
                QTextBoundaryFinder characters(QTextBoundaryFinder::Grapheme, text);
                int from = 0;
                while (characters.toNextBoundary() != -1) {
                    const int to = characters.position();
                    Glyph glyph;
                    glyph.text = text.mid(from, to - from);
                    glyph.column = column;
                    glyph.width = width;
                    glyph.offset = int(document.size());
                    glyph.foreground = foreground;
                    glyph.background = background;
                    glyph.style = style;
                    document += glyph.text;
                    glyphs.append(glyph);
                    column += width;
                    from = to;
                }
            }
            rows.append(glyphs);
        }
        anchor = std::min(anchor, int(document.size()));
        active = std::min(active, int(document.size()));
    }
    void updateInputMethod() {
        if (hasActiveFocus())
            QGuiApplication::inputMethod()->update(Qt::ImCursorRectangle);
    }
    QStringList rowTexts() const {
        QStringList texts;
        for (int row = 0; row < rows.size(); row++) {
            const int start = rowStarts.value(row);
            const int end = row + 1 < rowStarts.size() ? rowStarts[row + 1] - 1 : int(document.size());
            texts.append(document.mid(start, end - start));
        }
        return texts;
    }
    static QString trimmedEnd(const QString& text) {
        int end = int(text.size());
        while (end > 0 && text.at(end - 1).isSpace())
            end--;
        return text.left(end);
    }
    /// What arrived on the screen between two of its states, read as the new lines a person would
    /// see: the rows still there (scrolled up or not), then what was added to the last of them and
    /// below it. A screen redrawn in another way (cleared, or a full-screen program) gives nothing.
    static QString arrived(QStringList before, QStringList after) {
        for (auto& row : before) row = trimmedEnd(row);
        for (auto& row : after) row = trimmedEnd(row);
        while (!before.isEmpty() && before.last().isEmpty()) before.removeLast();
        while (!after.isEmpty() && after.last().isEmpty()) after.removeLast();
        if (after.isEmpty())
            return QString();
        if (before.isEmpty())
            return after.join(QLatin1Char('\n'));
        for (int shift = 0; shift < before.size(); shift++) {
            const int kept = int(before.size()) - shift;
            if (kept > after.size())
                continue;
            bool same = true;
            for (int i = 0; i + 1 < kept && same; i++)
                same = before[shift + i] == after[i];
            if (!same || !after[kept - 1].startsWith(before[shift + kept - 1]))
                continue;
            QString added = after[kept - 1].mid(before[shift + kept - 1].size());
            const QStringList below = after.mid(kept);
            if (!below.isEmpty())
                added += QLatin1Char('\n') + below.join(QLatin1Char('\n'));
            return added;
        }
        return QString();
    }
    // New output in the terminal a person is in is told to the screen reader: as an announcement
    // where Qt has them (6.8 and later) on Windows, where screen readers do not read a text field's
    // changes by themselves, and as inserted text elsewhere, which Orca reads in a terminal.
    void readOut(const QStringList& before, const QStringList& after) {
        QString added = arrived(before, after);
        if (added.trimmed().isEmpty())
            return;
        if (typedAt.isValid() && typedAt.elapsed() < 1500 && !typed.isEmpty()) {
            int same = 0;
            while (same < added.size() && same < typed.size() && added.at(same) == typed.at(same))
                same++;
            typed = typed.mid(same);
            added = added.mid(same);
            if (added.trimmed().isEmpty())
                return;
        }
#if defined(Q_OS_WIN)
        if (!hasActiveFocus())
            return;
        pending += added;
        if (pending.size() > 4000)
            pending = pending.right(4000);
        speakLater.start();
#else
        QAccessibleTextInsertEvent event(this, std::max(0, int(document.size()) - int(added.size())), added);
        QAccessible::updateAccessibility(&event);
#endif
    }
    void speakPending() {
        QString text = pending.trimmed();
        pending.clear();
        if (text.isEmpty() || !hasActiveFocus())
            return;
        // A long burst is read from its end: the last lines are the ones a person wants.
        if (text.size() > 1500)
            text = text.right(1500);
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
        QAccessibleAnnouncementEvent event(this, text);
        event.setPoliteness(QAccessible::AnnouncementPoliteness::Polite);
        QAccessible::updateAccessibility(&event);
#else
        QAccessibleTextInsertEvent event(this, std::max(0, int(document.size()) - int(text.size())), text);
        QAccessible::updateAccessibility(&event);
#endif
    }
    void cursorMoved() {
        if (QAccessible::isActive() && hasActiveFocus()) {
            QAccessibleTextCursorEvent event(this, cursorOffset());
            QAccessible::updateAccessibility(&event);
        }
    }

    // The terminal for a screen reader: named for its tab, with the screen's text to read (line by
    // line, word by word, at the cursor) and nothing to change.
    class TerminalAccessible : public QAccessibleObject, public QAccessibleTextInterface {
    public:
        explicit TerminalAccessible(TerminalGrid* item) : QAccessibleObject(item) {}
        TerminalGrid* grid() const { return static_cast<TerminalGrid*>(object()); }
        QWindow* window() const override { return grid() ? grid()->window() : nullptr; }
        QAccessibleInterface* parent() const override {
            if (!grid())
                return nullptr;
            for (QQuickItem* item = grid()->parentItem(); item; item = item->parentItem())
                if (QAccessibleInterface* found = QAccessible::queryAccessibleInterface(item))
                    return found;
            return grid()->window() ? QAccessible::queryAccessibleInterface(grid()->window()) : nullptr;
        }
        QAccessibleInterface* child(int) const override { return nullptr; }
        int childCount() const override { return 0; }
        int indexOfChild(const QAccessibleInterface*) const override { return -1; }
        QAccessibleInterface* childAt(int, int) const override { return nullptr; }
        QAccessibleInterface* focusChild() const override { return nullptr; }
        QRect rect() const override { return grid() ? grid()->screenRect() : QRect(); }
        QAccessible::Role role() const override {
#if defined(Q_OS_WIN)
            // Windows screen readers read a text field's lines; a terminal role is not one they know there.
            return QAccessible::EditableText;
#else
            return QAccessible::Terminal;
#endif
        }
        QAccessible::State state() const override {
            QAccessible::State state;
            if (!grid())
                return state;
            state.focusable = grid()->isEnabled();
            state.focused = grid()->hasActiveFocus();
            state.readOnly = true;
            state.multiLine = true;
            state.selectableText = true;
            state.invisible = !grid()->isVisible();
            state.disabled = !grid()->isEnabled();
            return state;
        }
        QString text(QAccessible::Text kind) const override {
            if (!grid())
                return QString();
            if (kind == QAccessible::Name)
                return grid()->accessibleLabel();
            return QString();
        }
        void setText(QAccessible::Text, const QString&) override {}
        void* interface_cast(QAccessible::InterfaceType type) override {
            return type == QAccessible::TextInterface ? static_cast<QAccessibleTextInterface*>(this) : nullptr;
        }
        void selection(int index, int* start, int* end) const override {
            *start = *end = 0;
            if (index == 0 && grid() && grid()->selectionEnd() > grid()->selectionStart()) {
                *start = grid()->selectionStart();
                *end = grid()->selectionEnd();
            }
        }
        int selectionCount() const override { return grid() && grid()->selectionEnd() > grid()->selectionStart() ? 1 : 0; }
        void addSelection(int start, int end) override { if (grid()) grid()->select(start, end); }
        void removeSelection(int) override { if (grid()) grid()->deselect(); }
        void setSelection(int, int start, int end) override { if (grid()) grid()->select(start, end); }
        int cursorPosition() const override { return grid() ? grid()->cursorOffset() : 0; }
        void setCursorPosition(int) override {}
        QString text(int start, int end) const override { return grid() ? grid()->getText(start, end) : QString(); }
        int characterCount() const override { return grid() ? int(grid()->plainText().size()) : 0; }
        QRect characterRect(int offset) const override { return grid() ? grid()->characterRect(offset) : QRect(); }
        int offsetAtPoint(const QPoint& point) const override {
            if (!grid() || !grid()->window())
                return -1;
            const QPointF local = grid()->mapFromScene(grid()->window()->mapFromGlobal(point));
            return grid()->positionAt(local.x(), local.y());
        }
        void scrollToSubstring(int, int) override {}
        QString attributes(int offset, int* start, int* end) const override {
            *start = 0;
            *end = characterCount();
            Q_UNUSED(offset);
            return QString();
        }
    };

    QString source;
    QString document;
    QVector<QVector<Glyph>> rows;
    QVector<int> rowStarts;
    QFont shownFont;
    QColor ink = QColor(QStringLiteral("#dedede"));
    QColor chosenBackground = QColor(QStringLiteral("#42637a"));
    QColor chosenText = QColor(Qt::white);
    qreal widthOfCell = 8;
    qreal heightOfCell = 16;
    int anchor = 0;
    int active = 0;
    bool mouseSelects = true;
    bool dragging = false;
    int rowOfCursor = 0;
    int columnOfCursor = 0;
    QString preedit;
    QString label;
    QString typed;
    QElapsedTimer typedAt;
    QString pending;
    QTimer speakLater;
};

inline void initialize_terminal_grid() {
    qmlRegisterType<TerminalGrid>("LinXTerm.Terminal", 1, 0, "TerminalGrid");
}
#endif
