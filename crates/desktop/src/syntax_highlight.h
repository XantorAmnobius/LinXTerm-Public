#ifndef LINXTERM_SYNTAX_HIGHLIGHT_H
#define LINXTERM_SYNTAX_HIGHLIGHT_H
// A guard rather than #pragma once: the build reaches this file by two paths.
// Colours the remote editor's text by the kind of file it is. It only adds formatting: the text
// itself is never changed, so what is saved is exactly what was typed. What each language is comes from
// editor_languages.json and the person's own file.
#include <QtCore/QList>
#include <QtCore/QObject>
#include <QtCore/QPointer>
#include <QtCore/QRegularExpression>
#include <QtCore/QVariantMap>
#include <QtGui/QColor>
#include <QtGui/QSyntaxHighlighter>
#include <QtGui/QTextCharFormat>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtGui/QTextLayout>
#include <QtQml/qqml.h>
#include <QtQuick/QQuickTextDocument>

class LinxRules : public QSyntaxHighlighter {
public:
    explicit LinxRules(QTextDocument* document) : QSyntaxHighlighter(document) {}
    /// A language as `editor_languages.rs` describes it, and the colours it uses; empty for plain text.
    void setLanguage(const QVariantMap& language, const QVariantMap& colours, bool light) {
        spans.clear();
        rules.clear();
        const auto format = [&](const QString& name) {
            const QVariantMap both = colours.value(name).toMap();
            const QColor colour(both.isEmpty() ? name : both.value(light ? QStringLiteral("light") : QStringLiteral("dark")).toString());
            QTextCharFormat made;
            if (colour.isValid())
                made.setForeground(colour);
            return made;
        };
        const auto words = [&](const char* key) { return language.value(QLatin1String(key)).toStringList(); };
        const bool anyCase = language.value(QStringLiteral("ignore_case")).toBool();
        const auto add = [&](const QString& pattern, const QTextCharFormat& format, bool over, bool anyCase) {
            QRegularExpression made(pattern, anyCase ? QRegularExpression::CaseInsensitiveOption : QRegularExpression::NoPatternOption);
            if (made.isValid())
                rules.append({made, format, over});
        };
        const auto list = [&](const char* key, const char* colour) {
            QStringList all = words(key);
            for (auto& word : all)
                word = QRegularExpression::escape(word);
            if (!all.isEmpty())
                add(QStringLiteral("(?<![\\w])(?:") + all.join(QLatin1Char('|')) + QStringLiteral(")(?![\\w])"), format(QLatin1String(colour)), false, anyCase);
        };
        if (!language.isEmpty()) {
            const QString escape = language.contains(QStringLiteral("escape")) ? language.value(QStringLiteral("escape")).toString() : QStringLiteral("\\");
            const auto string = format(QStringLiteral("string")), comment = format(QStringLiteral("comment"));
            for (const auto& one : words("strings"))
                spans.append({one, one, escape, false, false, string});
            for (const auto& one : words("long_strings"))
                spans.append({one, one, escape, true, false, string});
            for (const auto& one : words("comments"))
                spans.append({one, QString(), QString(), false, language.value(QStringLiteral("comment_after_space")).toBool(), comment});
            const auto blocks = language.value(QStringLiteral("block_comments")).toList();
            for (const auto& one : blocks) {
                const auto ends = one.toStringList();
                if (ends.size() == 2 && !ends[0].isEmpty() && !ends[1].isEmpty())
                    spans.append({ends[0], ends[1], QString(), true, false, comment});
            }
            list("keywords", "keyword");
            list("types", "type");
            list("names", "name");
            if (!language.contains(QStringLiteral("numbers")) || language.value(QStringLiteral("numbers")).toBool())
                add(QStringLiteral("(?<![\\w.])(0[xX][0-9A-Fa-f_]+|0[bB][01_]+|[0-9][0-9_]*(\\.[0-9]+)?([eE][+-]?[0-9]+)?)(?![\\w])"), format(QStringLiteral("number")), false, false);
            const auto own = language.value(QStringLiteral("rules")).toList();
            for (const auto& one : own) {
                const auto rule = one.toMap();
                add(rule.value(QStringLiteral("match")).toString(), format(rule.value(QStringLiteral("colour")).toString()), rule.value(QStringLiteral("over_strings")).toBool(), anyCase);
            }
        }
        rehighlight();
    }
    QString colourAt(int position) const {
        const QTextBlock block = document()->findBlock(position);
        if (!block.isValid() || !block.layout())
            return QString();
        const int offset = position - block.position();
        const auto formats = block.layout()->formats();
        for (const auto& range : formats) {
            if (offset >= range.start && offset < range.start + range.length && range.format.hasProperty(QTextFormat::ForegroundBrush))
                return range.format.foreground().color().name();
        }
        return QString();
    }

protected:
    // Strings and comments are found from left to right, as whichever begins first holds the other: a # in a
    // string begins no comment. The words and rules then colour what is outside them.
    void highlightBlock(const QString& text) override {
        setCurrentBlockState(0);
        const int size = int(text.length());
        QList<QPair<int, int>> taken;
        const auto take = [&](int from, int to, const Span& span) {
            setFormat(from, to - from, span.format);
            taken.append({from, to});
        };
        int at = 0;
        const int within = previousBlockState() - 1;
        if (within >= 0 && within < spans.size()) {
            const int end = closing(spans[within], text, 0);
            at = end < 0 ? size : end;
            take(0, at, spans[within]);
            if (end < 0)
                setCurrentBlockState(within + 1);
        }
        // Where each kind begins next, so that a long line is not searched again for every string in it.
        QList<int> next(spans.size(), -2);
        while (at < size) {
            int best = -1;
            for (int i = 0; i < spans.size(); i++) {
                if (next[i] != -1 && next[i] < at)
                    next[i] = opening(spans[i], text, at);
                if (next[i] >= 0 && (best < 0 || next[i] < next[best] || (next[i] == next[best] && spans[i].from.length() > spans[best].from.length())))
                    best = i;
            }
            if (best < 0)
                break;
            const auto& span = spans[best];
            const int from = next[best], inside = from + int(span.from.length());
            const int end = span.to.isEmpty() ? size : closing(span, text, inside);
            if (end < 0 && !span.lines) {
                // Not closed on its line, such as the apostrophe in "don't": no string.
                at = inside;
                continue;
            }
            if (end < 0)
                setCurrentBlockState(best + 1);
            at = end < 0 ? size : end;
            take(from, at, span);
        }
        for (const auto& rule : rules) {
            int seen = 0;
            auto matches = rule.pattern.globalMatch(text);
            while (matches.hasNext()) {
                const auto match = matches.next();
                const int from = int(match.capturedStart());
                if (!rule.over) {
                    while (seen < taken.size() && taken[seen].second <= from)
                        seen++;
                    if (seen < taken.size() && taken[seen].first <= from)
                        continue;
                }
                setFormat(from, int(match.capturedLength()), rule.format);
            }
        }
    }

private:
    /// A string or comment: what it begins and ends with, or to the end of the line.
    struct Span {
        QString from, to, escape;
        bool lines = false, afterSpace = false;
        QTextCharFormat format;
    };
    struct Rule {
        QRegularExpression pattern;
        QTextCharFormat format;
        bool over = false;
    };
    static int opening(const Span& span, const QString& text, int at) {
        for (int found = int(text.indexOf(span.from, at)); found >= 0; found = int(text.indexOf(span.from, found + 1)))
            if (!span.afterSpace || found == 0 || text[found - 1].isSpace())
                return found;
        return -1;
    }
    /// Just after the end, or -1 when it is on a later line.
    static int closing(const Span& span, const QString& text, int at) {
        for (int i = at; i < text.length(); i++) {
            if (!span.escape.isEmpty() && text[i] == span.escape[0]) {
                i++;
                continue;
            }
            if (QStringView(text).mid(i).startsWith(span.to))
                return i + int(span.to.length());
        }
        return -1;
    }
    QList<Span> spans;
    QList<Rule> rules;
};

/// What the editor asks of its text besides Qt's own: colours, and changes that Undo takes back in one step.
class SyntaxHighlight : public QObject {
    Q_OBJECT
    Q_PROPERTY(QQuickTextDocument* document READ document WRITE setDocument NOTIFY documentChanged)
    Q_PROPERTY(QVariantMap language READ language WRITE setLanguage NOTIFY languageChanged)
    Q_PROPERTY(QVariantMap colours READ colours WRITE setColours NOTIFY coloursChanged)
    Q_PROPERTY(bool light READ light WRITE setLight NOTIFY lightChanged)

public:
    explicit SyntaxHighlight(QObject* parent = nullptr) : QObject(parent) {}
    QQuickTextDocument* document() const { return source; }
    void setDocument(QQuickTextDocument* document) {
        if (source == document)
            return;
        source = document;
        // The document owns its highlighter, so it may already have gone with it.
        delete rules.data();
        if (source && source->textDocument()) {
            rules = new LinxRules(source->textDocument());
            apply();
        }
        emit documentChanged();
    }
    QVariantMap language() const { return chosen; }
    void setLanguage(const QVariantMap& language) {
        if (chosen == language)
            return;
        chosen = language;
        apply();
        emit languageChanged();
    }
    QVariantMap colours() const { return palette; }
    void setColours(const QVariantMap& colours) {
        if (palette == colours)
            return;
        palette = colours;
        apply();
        emit coloursChanged();
    }
    bool light() const { return onLight; }
    void setLight(bool light) {
        if (onLight == light)
            return;
        onLight = light;
        apply();
        emit lightChanged();
    }
    /// Puts text in place of what is between two positions, as one step of Undo.
    Q_INVOKABLE void replace(int from, int to, const QString& text) {
        if (!source || !source->textDocument())
            return;
        QTextCursor cursor(source->textDocument());
        cursor.beginEditBlock();
        cursor.setPosition(from);
        cursor.setPosition(to, QTextCursor::KeepAnchor);
        cursor.insertText(text);
        cursor.endEditBlock();
    }
    /// Whether an expression from the languages file finds something here; one that is not right never does.
    Q_INVOKABLE static bool finds(const QString& pattern, const QString& text) {
        if (pattern.isEmpty())
            return false;
        const QRegularExpression made(pattern);
        return made.isValid() && made.match(text).hasMatch();
    }
    /// What is wrong with an expression, or empty.
    Q_INVOKABLE static QString problem(const QString& pattern) {
        const QRegularExpression made(pattern);
        return made.isValid() ? QString() : made.errorString();
    }

signals:
    void documentChanged();
    void languageChanged();
    void coloursChanged();
    void lightChanged();

private:
    // The three can change together, so the text is coloured again once, when they have.
    void apply() {
        if (pending)
            return;
        pending = true;
        QMetaObject::invokeMethod(this, [this] {
            pending = false;
            if (rules)
                rules->setLanguage(chosen, palette, onLight);
        }, Qt::QueuedConnection);
    }
    bool onLight = false;
    bool pending = false;
    QPointer<QQuickTextDocument> source;
    QPointer<LinxRules> rules;
    QVariantMap chosen;
    QVariantMap palette;
};

inline void initialize_highlighting() {
    qmlRegisterType<SyntaxHighlight>("LinXTerm.Text", 1, 0, "SyntaxHighlight");
}

#endif
