import QtQuick
import QtQuick.Controls.Basic as Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
import LinXTerm.Dialogs 1.0 as LinxDialogs
Basic.Dialog {
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    id: dialog
    implicitWidth: 460
    // Enter accepts and Escape cancels, in every dialog. A dialog can name its buttons; otherwise
    // Enter presses the one going-ahead button (the green tick: OK, Yes, Continue, Save...) and
    // Escape the one backing-out button (the red cross: Cancel, No, Close). A dialog with several
    // of either leaves Enter alone and closes on Escape only when it may.
    property Item defaultButton: null
    property Item cancelButton: null
    // False for a question that comes up by itself and is about trust: an unknown host key or certificate.
    // The Enter a person was typing somewhere else must not say yes to it, so the button that refuses has
    // the keyboard, and nothing but the other button itself accepts.
    property bool enterAccepts: true
    // A click beside a dialog never closes it: what was typed in it would be gone.
    closePolicy: Basic.Popup.CloseOnEscape
    focus: true
    LinxDialogs.DialogKeys { target: dialog; onEnterPressed: dialog.pressDefault(); onEscapePressed: dialog.pressCancel() }
    function markedButtons(item, symbol, found) {
        if (!item || item.visible === false) return found
        if (item.symbol === symbol && item.enabled && item.clicked !== undefined) found.push(item)
        const children = item.children || []
        for (let i = 0; i < children.length; i++) markedButtons(children[i], symbol, found)
        return found
    }
    function onlyMarked(symbol) {
        const footerButtons = markedButtons(dialog.footer, symbol, [])
        if (footerButtons.length) return footerButtons.length === 1 ? footerButtons[0] : null
        const contentButtons = markedButtons(dialog.contentItem, symbol, [])
        return contentButtons.length === 1 ? contentButtons[0] : null
    }
    function usable(button) { return !!button && button.visible && button.enabled }
    function pressDefault() {
        if (!dialog.enterAccepts) return false
        const button = dialog.defaultButton || dialog.onlyMarked("accept")
        if (dialog.usable(button)) { button.clicked(); return true }
        return false
    }
    function pressCancel() {
        const button = dialog.cancelButton || dialog.onlyMarked("cancel")
        if (dialog.usable(button)) { button.clicked(); return true }
        if (dialog.closePolicy & Basic.Popup.CloseOnEscape) { dialog.reject(); return true }
        return false
    }
    padding: AppStyle.Density.padding+2
    // A border all round, in the colour every popup's edge uses, so a dialog stands out from what is
    // behind it. Square corners keep it unbroken beside the title, which is inset by a pixel to leave it showing.
    readonly property color borderColor: AppStyle.Theme.edgeOf("dialogEdge", AppStyle.Theme.color("#606060"))
    background: Rectangle {
        color: AppStyle.Theme.seeThrough(dialog.palette.window, AppStyle.Theme.dialogOpacity); border.color: dialog.borderColor
        radius: AppStyle.Theme.radius("dialog",0); border.width: AppStyle.Theme.borderWidth
        ThemeShadow { radius: parent.radius }
        ThemeGlass { radius: parent.radius; visible: AppStyle.Theme.dialogOpacity < 1 }
    }
    function focusRefusal() {
        const button = dialog.cancelButton || dialog.onlyMarked("cancel")
        if (dialog.usable(button)) button.forceActiveFocus(Qt.TabFocusReason)
    }
    onOpened: { if (moved) keepInView(); if (!enterAccepts) focusRefusal() }
    // Every dialog with a title can be moved by its title, to see what is behind it. Moved once, it
    // stays where it was put, each time it opens, as long as some of it can still be seen.
    property bool movable: true
    property bool moved: false
    // A dialog that can be maximized has a button for it at the right of its title, and a
    // double-click on the title does the same. The dialog decides its own maximized size.
    property bool maximizable: false
    property bool maximized: false
    property point placeBeforeMaximized
    function toggleMaximized() {
        if (!dialog.maximizable) return
        if (!dialog.maximized) {
            dialog.placeBeforeMaximized = Qt.point(dialog.x, dialog.y)
            dialog.maximized = true
            if (dialog.moved) { dialog.x = 0; dialog.y = 0 }
        } else {
            dialog.maximized = false
            if (dialog.moved) { dialog.x = dialog.placeBeforeMaximized.x; dialog.y = dialog.placeBeforeMaximized.y; dialog.keepInView() }
        }
    }
    // The window's size, read from the title's own item: on Qt 6.4 the compiled QML took a popup's
    // parent for a plain object and read its height from the wrong place.
    function keepInView() {
        const width = titleDrag.areaWidth, height = titleDrag.areaHeight
        if (width <= 0 || height <= 0) return
        dialog.x = Math.max(80 - dialog.width, Math.min(dialog.x, width - 80))
        dialog.y = Math.max(0, Math.min(dialog.y, height - 40))
    }
    function moveBy(dx, dy) {
        if (!dialog.moved) {
            // Centred by its anchors until now: it keeps the place it is in, and is placed by hand from then on.
            const x = dialog.x, y = dialog.y
            dialog.anchors.centerIn = undefined
            dialog.x = x; dialog.y = y; dialog.moved = true
        }
        dialog.x += dx; dialog.y += dy
        dialog.keepInView()
    }
    header: UiLabel {
        text:dialog.title;visible:text.length>0;font.bold:true;font.pixelSize:AppStyle.Typography.px(12)
        padding:AppStyle.Density.padding;rightPadding:dialog.maximizable ? 34 : AppStyle.Density.padding;elide:Text.ElideRight
        // Inset, so that the title does not cover the dialog's border.
        topInset:1;leftInset:1;rightInset:1
        // With glass or rounded corners the dialog's own background shows, which a solid strip would cover.
        background:Rectangle {color:AppStyle.Theme.dialogOpacity < 1 || (dialog.background && dialog.background.radius > 0) ? "transparent" : dialog.palette.window}
        MouseArea {
            id: titleDrag; objectName: "DialogTitleDrag"
            property real areaWidth: Window.width
            property real areaHeight: Window.height
            anchors.fill: parent; enabled: dialog.movable; cursorShape: enabled && !dialog.maximized ? Qt.SizeAllCursor : Qt.ArrowCursor
            preventStealing: true
            property point last
            onPressed: function(mouse) { last = mapToItem(null, mouse.x, mouse.y) }
            onDoubleClicked: dialog.toggleMaximized()
            onPositionChanged: function(mouse) {
                if (dialog.maximized) return
                const at = mapToItem(null, mouse.x, mouse.y)
                dialog.moveBy(at.x - last.x, at.y - last.y)
                last = at
            }
        }
        Basic.ToolButton {
            objectName: "DialogMaximize"; visible: dialog.maximizable
            anchors.right: parent.right; anchors.rightMargin: 4; anchors.verticalCenter: parent.verticalCenter
            implicitWidth: 26; implicitHeight: 22; padding: 2
            icon.source: AppStyle.Theme.icon(dialog.maximized ? "restore" : "maximize")
            icon.color: "transparent"; icon.width: 16; icon.height: 16
            Basic.ToolTip.visible: hovered; Basic.ToolTip.delay: 600
            Basic.ToolTip.text: dialog.maximized ? "Restore" : "Maximize"
            Accessible.name: dialog.maximized ? "Restore" : "Maximize"
            onClicked: dialog.toggleMaximized()
        }
    }
    footer: Basic.DialogButtonBox {
        visible: count>0; padding: AppStyle.Density.padding; spacing: AppStyle.Density.gap
        implicitWidth: count>0 ? Math.max(180,count*88+(count-1)*spacing+padding*2) : 0
        implicitHeight: visible ? AppStyle.Density.height+padding*2 : 0
        // Green for going ahead, red for not: OK, Yes and Apply, then Cancel, No and Close.
        delegate: UiButton {
            readonly property int role: Basic.DialogButtonBox.buttonRole
            readonly property string symbol: role===Basic.DialogButtonBox.AcceptRole || role===Basic.DialogButtonBox.YesRole || role===Basic.DialogButtonBox.ApplyRole ? "accept"
                : role===Basic.DialogButtonBox.RejectRole || role===Basic.DialogButtonBox.NoRole ? "cancel" : ""
            icon.source: symbol.length ? AppStyle.Theme.icon(symbol) : ""
            icon.color: "transparent"; icon.width: 16; icon.height: 16
            implicitWidth: Math.max(80,implicitContentWidth+leftPadding+rightPadding)
        }
    }
}
