import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import LinXTerm.Style 1.0 as AppStyle
import LinXTerm.Terminal 1.0

// One terminal view. The window decides which tab each pane shows, and where the pane sits.
Rectangle {
    id: pane
    required property var controller
    required property int slot
    readonly property var manager: controller.manager
    readonly property string tabId: slot < controller.paneTabs.length ? controller.paneTabs[slot] : ""
    readonly property bool focused: controller.focusedSlot === slot
    readonly property bool splitting: controller.paneCount > 1
    readonly property var tab: controller.terminals.find(t => t.id === tabId) || null
    readonly property int tabNumber: controller.terminals.findIndex(t => t.id === tabId) + 1
    readonly property int fontSize: controller.fontSizeFor(tabId)
    // The grid's own cells, which every column, the cursor and mouse reports are measured in.
    readonly property real cellWidth: terminalText.cellWidth
    readonly property real cellHeight: terminalText.cellHeight
    property alias textItem: terminalText
    property alias notice: quietNotice
    property var frame: ({})
    property string frameTarget: ""
    // The program asked for the mouse, and the user has not turned that off.
    readonly property bool reportingMouse: tabId !== "" && frame.mouse === true && controller.preferences.mouse_reporting !== false
    property bool restoringSelection: false
    property real wheelRemainder: 0
    // Lines end in padding and the text document separates them with its own characters.
    function selectionForCopy() {
        return terminalText.selectedText.replace(/\u00a0/g, " ").split(/[\u2028\u2029\n]/).map(line => line.replace(/\s+$/, "")).join("\n")
    }
    function copySelection() { if (terminalText.selectedText.length) controller.copyText(selectionForCopy()) }
    // Other parts of the screen change while you select, as a clock or status bar does. Only a change to
    // the selected text itself ends the selection.
    function applyFrame(value) {
        const start = terminalText.selectionStart, end = terminalText.selectionEnd, kept = terminalText.selectedText
        restoringSelection = true
        frame = JSON.parse(value)
        if (end > start) {
            terminalText.select(start, end)
            if (terminalText.selectedText !== kept) terminalText.deselect()
        }
        restoringSelection = false
    }
    // Double-click selects a word as the separators in Settings say, not by the text widget's rule.
    readonly property string separators: controller.preferences.word_separators === undefined ? " \t'\"()[]{}<>,;|`" : controller.preferences.word_separators
    function wordAt(position) {
        const text = terminalText.getText(0, terminalText.length)
        const stop = c => c === "\n" || c === "\u2028" || c === "\u2029" || separators.includes(c) || (c === "\u00a0" && separators.includes(" "))
        if (position < 0 || position >= text.length || stop(text[position])) return null
        let start = position, end = position
        while (start > 0 && !stop(text[start - 1])) start--
        while (end < text.length && !stop(text[end])) end++
        return [start, end]
    }
    // What the program calls its window shows in the title bar while its tab is the active one.
    onFrameChanged: if (tabId !== "" && (frame.title || "") !== (controller.programTitles[tabId] || "")) {
        const titles = Object.assign({}, controller.programTitles); titles[tabId] = frame.title || ""; controller.programTitles = titles
    }
    function column(x) { return Math.max(0, Math.floor((x - 7) / cellWidth)) }
    function row(y) { return Math.max(0, Math.floor((y - terminalText.y) / cellHeight)) }
    function sendMouse(action, button, mouse) { manager.terminal_mouse(tabId, action, button, column(mouse.x), row(mouse.y), mouse.modifiers) }
    objectName: "TerminalPane" + slot
    color: controller.terminalBackground
    clip: true
    // A theme's picture behind the text, faded towards the terminal's own background.
    ThemeBackdrop {kind:"terminal";anchors.fill:parent;tint:pane.color}
    FontMetrics { id: metrics; font: terminalText.font }
    Timer {
        interval: 35; repeat: true
        running: pane.visible && pane.tabId !== "" && pane.controller.visible && pane.controller.visibility !== Window.Minimized
        onTriggered: {
            const value = pane.manager.terminal_frame(pane.tabId, Math.floor(terminalText.height / pane.cellHeight), Math.floor((pane.width - 14) / pane.cellWidth), pane.frameTarget !== pane.tabId)
            if (value.length) { pane.applyFrame(value); pane.frameTarget = pane.tabId }
        }
    }
    // Names are often identical, so a split pane shows the same number as its tab.
    Rectangle {
        id: header
        visible: pane.splitting
        anchors.top: parent.top; width: parent.width
        height: visible ? headerLabel.implicitHeight + 6 : 0
        color: pane.focused ? AppStyle.Theme.color("#3b5364") : AppStyle.Theme.color("#25292d")
        UiLabel {
            id: headerLabel
            anchors.left: parent.left; anchors.right: execMark.visible ? execMark.left : parent.right; anchors.leftMargin: 7; anchors.rightMargin: 7; anchors.verticalCenter: parent.verticalCenter
            elide: Text.ElideRight; font.pixelSize: AppStyle.Typography.px(11)
            color: pane.focused ? AppStyle.Theme.color("#ffffff") : AppStyle.Theme.color("#b9c0c6")
            text: pane.tab ? pane.tabNumber + ". " + pane.tab.name : "Empty pane"
        }
        UiLabel {
            id: execMark
            visible: pane.tabId !== "" && pane.controller.workspace.multiExecReaches(pane.tabId)
            anchors.right: parent.right; anchors.rightMargin: 7; anchors.verticalCenter: parent.verticalCenter
            text: "MultiExec"; color: AppStyle.Theme.color("#ffe2a0"); font.pixelSize: AppStyle.Typography.px(11)
        }
        MouseArea { anchors.fill: parent; enabled: pane.tabId !== ""; onClicked: pane.controller.activateTab(pane.tabId) }
    }
    // Drawn cell by cell, so a wide character takes exactly two columns, with the selection and
    // input methods its own.
    TerminalGrid {
        id: terminalText
        anchors.fill: parent; anchors.margins: 7; anchors.topMargin: 7 + header.height
        enabled: pane.tabId !== ""
        selectByMouse: !pane.reportingMouse
        font.family: pane.controller.preferences.font_family
        font.weight: Font.Normal; font.italic: false; font.hintingPreference: Font.PreferDefaultHinting
        font.pixelSize: pane.fontSize
        cells: pane.tabId ? (pane.frame.cells || "[]") : "[]"
        cursorRow: pane.frame.row || 0; cursorColumn: pane.frame.column || 0
        // What a screen reader says for it; the screen's text and new output come from the item itself.
        accessibleLabel: pane.tab ? "Terminal, " + pane.tabNumber + ". " + pane.tab.name + (pane.frame.ended ? ", ended" : "") : "Empty terminal pane"
        Accessible.role: Accessible.EditableText; Accessible.name: accessibleLabel
        color: pane.controller.ink; selectionColor: "#42637a"; selectedTextColor: "white"
        onDoubleClicked: function(position) { const word = pane.wordAt(position); if (word) select(word[0], word[1]) }
        // What an input method composes and commits is typed into the terminal.
        onTextCommitted: function(text) { if (pane.tabId !== "" && !pane.frame.ended) { pane.controller.workspace.sendInput(pane.tabId, text, false); deselect() } }
        onSelectedTextChanged: if (pane.controller.preferences.auto_copy_selection && selectedText.length && !pane.restoringSelection) pane.copySelection()
        // Clicking a pane makes it the active terminal, just as clicking its tab does.
        onActiveFocusChanged: {
            // Not while a remote desktop or a page covers the panes: the keyboard coming back to the window can
            // pass through here, and put the terminal in front of the tab just opened (seen on Kubuntu 26).
            if (activeFocus && (pane.visible || pane.controller.activeTab === "") && pane.tabId !== "" && pane.controller.activeTab !== pane.tabId) pane.controller.activateTab(pane.tabId)
            // A program that asked hears when the terminal gains and loses focus: that program alone, as this
            // is not typing. Sent as typing it reached every MultiExec terminal and ended a macro's recording.
            if (pane.tabId !== "" && pane.frame.focus_reporting === true && !pane.frame.ended) pane.manager.terminal_focus(pane.tabId, activeFocus)
        }
        Keys.onPressed: function(event) {
            // Fun mode's Konami code watches keys; the key still goes to the terminal as before.
            if (pane.controller.funKey) pane.controller.funKey(event.key)
            const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
            const shift = (event.modifiers & Qt.ShiftModifier) !== 0
            if (!ctrl && event.text.length === 1 && event.text >= " ") noteTyped(event.text)
            // A Mac's Command, which Qt calls Ctrl, copies and pastes without Shift as well.
            if (ctrl && !shift && AppStyle.MacKeys.mac && event.key === Qt.Key_C) { pane.copySelection(); event.accepted = true; return }
            if (ctrl && !shift && AppStyle.MacKeys.mac && event.key === Qt.Key_V) { pane.controller.pasteClipboard(); event.accepted = true; return }
            if (ctrl && shift && event.key === Qt.Key_C) { pane.copySelection(); event.accepted = true; return }
            if (ctrl && shift && event.key === Qt.Key_V) { pane.controller.pasteClipboard(); event.accepted = true; return }
            if (shift && !ctrl && event.key === Qt.Key_Insert) { pane.controller.pasteClipboard(); event.accepted = true; return }
            if (ctrl && !shift && event.key === Qt.Key_Insert) { pane.copySelection(); event.accepted = true; return }
            if (shift && event.key === Qt.Key_PageUp) { pane.manager.scroll_terminal(pane.tabId, 20); event.accepted = true; return }
            if (shift && event.key === Qt.Key_PageDown) { pane.manager.scroll_terminal(pane.tabId, -20); event.accepted = true; return }
            if (pane.controller.macroOwnsKey(event)) { event.accepted = true; return }
            const prefs = pane.controller.preferences
            const modes = {application_cursor: pane.frame.application_cursor === true, backspace_ctrl_h: prefs.backspace_ctrl_h === true,
                application_keypad: pane.frame.application_keypad === true && prefs.keypad_application === true, alt_meta: prefs.alt_meta === true}
            const value = pane.manager.terminal_key_sequence(event.key, event.modifiers, event.text, JSON.stringify(modes))
            if (value.length) {
                pane.controller.workspace.sendInput(pane.tabId, value, false); deselect(); event.accepted = true
            }
        }
    }
    Rectangle {
        readonly property int style: pane.frame.cursor_style || 0
        x: 7 + (pane.frame.column || 0) * pane.cellWidth; y: terminalText.y + (pane.frame.row || 0) * pane.cellHeight + (style === 3 || style === 4 ? pane.cellHeight - height : 0)
        width: style >= 5 ? 2 : pane.cellWidth; height: style === 3 || style === 4 ? 2 : pane.cellHeight; color: pane.controller.terminalCursor; opacity: style >= 3 ? 1 : 0.55
        visible: pane.tabId !== "" && pane.frame.cursor === true && terminalText.activeFocus
    }
    // With the mouse reported, Shift still reaches selection and the local menu, as in xterm.
    MouseArea {
        anchors.fill: parent; enabled: pane.tabId !== ""
        acceptedButtons: pane.reportingMouse ? (Qt.LeftButton | Qt.MiddleButton | Qt.RightButton) : Qt.RightButton
        hoverEnabled: pane.reportingMouse && pane.frame.mouse_motion === true
        property int reported: 0
        property int lastColumn: -1
        property int lastRow: -1
        property bool localRight: false
        onPressed: function(mouse) {
            pane.controller.activateTab(pane.tabId)
            if (pane.reportingMouse && !(mouse.modifiers & Qt.ShiftModifier)) {
                terminalText.forceActiveFocus()
                reported |= mouse.button; pane.sendMouse(0, mouse.button, mouse)
                lastColumn = pane.column(mouse.x); lastRow = pane.row(mouse.y)
                localRight = false
            } else if (mouse.button === Qt.RightButton) {
                localRight = true
            } else {
                mouse.accepted = false
            }
        }
        onReleased: function(mouse) {
            if (reported & mouse.button) { reported &= ~mouse.button; pane.sendMouse(1, mouse.button, mouse) }
        }
        onCanceled: reported = 0
        function moved(mouse) {
            if (!pane.reportingMouse) return
            const column = pane.column(mouse.x), row = pane.row(mouse.y)
            if (column === lastColumn && row === lastRow) return
            lastColumn = column; lastRow = row
            const held = reported & Qt.LeftButton ? Qt.LeftButton : reported & Qt.MiddleButton ? Qt.MiddleButton : reported & Qt.RightButton ? Qt.RightButton : 0
            pane.sendMouse(2, held, mouse)
        }
        onPositionChanged: function(mouse) { moved(mouse) }
        onExited: { lastColumn = -1; lastRow = -1 }
        onClicked: function(mouse) {
            if (!localRight || mouse.button !== Qt.RightButton) return
            localRight = false
            if (pane.controller.preferences.right_click_paste) pane.controller.pasteClipboard()
            else pane.controller.showTerminalMenu()
        }
        onWheel: function(wheel) {
            pane.wheelRemainder += wheel.angleDelta.y
            while (Math.abs(pane.wheelRemainder) >= 120) {
                const up = pane.wheelRemainder > 0
                pane.wheelRemainder -= up ? 120 : -120
                pane.manager.terminal_wheel(pane.tabId, up, pane.column(wheel.x), pane.row(wheel.y), wheel.modifiers, pane.reportingMouse)
            }
            wheel.accepted = true
        }
    }
    UiLabel {
        anchors.centerIn: parent; visible: pane.tabId === ""; width: Math.max(0, parent.width - 24)
        horizontalAlignment: Text.AlignHCenter; wrapMode: Text.WordWrap
        text: "New connections open here."; color: pane.controller.muted; font.pixelSize: AppStyle.Typography.px(11)
    }
    UiLabel {
        anchors.right: parent.right; anchors.top: header.bottom; anchors.margins: 12
        visible: pane.tabId !== "" && pane.frame.scrollback > 0
        text: "Scrollback · " + pane.frame.scrollback + " lines"; color: AppStyle.Theme.color("#d5c37b"); font.pixelSize: AppStyle.Typography.px(11)
    }
    // Typing that nothing came back for. Over the terminal rather than above it: a
    // change of size makes the console draw itself again, which would look like an answer.
    Rectangle {
        id: quietNotice
        objectName: "QuietNotice" + pane.slot
        readonly property var quiet: pane.tabId !== "" ? (pane.controller.workspace.reconnects[pane.tabId] || {}).no_reply || null : null
        property bool dismissed: false
        function reconnect() { const done = JSON.parse(pane.manager.reconnect_action("restart", JSON.stringify({id: pane.tabId}))); if (!done.ok) pane.manager.notice = done.error; terminalText.forceActiveFocus(); return done }
        // To this terminal alone, also with MultiExec on: in another one Ctrl+Q can end a program.
        function resume() { pane.manager.terminal_input(pane.tabId, "\x11", false); terminalText.forceActiveFocus() }
        visible: quiet !== null && !dismissed
        onQuietChanged: if (quiet === null) dismissed = false
        // At the other end of the terminal from where the typing is.
        readonly property bool below: terminalText.y + ((pane.frame.row || 0) + 1) * pane.cellHeight < header.height + height + 7
        y: below ? pane.height - height : header.height
        anchors.left: parent.left; anchors.right: parent.right
        height: quietRow.implicitHeight + 12
        color: AppStyle.Theme.color("#303b43"); border.width: 1; border.color: AppStyle.Theme.color("#8fb4cc")
        // A click on the notice is not one on the program behind it.
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: function(wheel) { wheel.accepted = true } }
        RowLayout {
            id: quietRow
            anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter; anchors.leftMargin: 10; anchors.rightMargin: 6; spacing: 7
            UiLabel {
                objectName: "QuietNoticeText" + pane.slot
                Layout.fillWidth: true; wrapMode: Text.WordWrap
                Accessible.role: Accessible.AlertMessage; Accessible.name: text
                text: !quietNotice.quiet ? "" : quietNotice.quiet.paused
                    ? "Output is paused: Ctrl+S was pressed in this terminal. Ctrl+Q continues it."
                    : "No reply to your typing for " + quietNotice.quiet.seconds + " s. The connection may be lost. Reconnect starts a new one and ends what runs in this one."
            }
            IconButton { objectName: "QuietResume" + pane.slot; symbol: "play"; text: "Continue output"; visible: !!quietNotice.quiet && quietNotice.quiet.paused; onClicked: quietNotice.resume() }
            IconButton { objectName: "QuietReconnect" + pane.slot; symbol: "reconnect"; text: "Reconnect"; visible: !!quietNotice.quiet && !quietNotice.quiet.paused; onClicked: quietNotice.reconnect() }
            IconButton { objectName: "QuietDismiss" + pane.slot; symbol: "cancel"; text: "Dismiss"; onClicked: quietNotice.dismissed = true }
        }
    }
    // Drawn last so a focused pane's edge shows above its terminal text.
    Rectangle { anchors.fill: parent; visible: pane.splitting && pane.focused; color: "transparent"; border.width: 1; border.color: AppStyle.Theme.color("#8fb4cc") }
}
