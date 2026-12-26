import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Transfers on one file connection: what is waiting, what is running, and what became of the rest.
// In the file panel it shows what is running or waiting, as it happens, and what failed, until it is
// tried again or cleared (a copy the connection broke off went from the panel unseen);
// as a page of the left panel (Transfers) it shows all of them, the finished ones too.
ColumnLayout {
    id: view
    required property var panel
    property bool page: false
    property var queue: ({items: [], paused: false, waiting: 0})
    readonly property var allItems: queue.items || []
    readonly property var items: page ? allItems : allItems.filter(i => i.state === "waiting" || i.state === "running" || i.state === "failed")
    readonly property int finished: allItems.length - allItems.filter(i => i.state === "waiting" || i.state === "running").length
    visible: page || items.length > 0
    spacing: 2
    Layout.fillWidth: true
    function act(command, extra) {
        const result = panel.call(command, Object.assign({id: panel.activeId}, extra || {}))
        if (result.ok) queue = result.queue
        return result
    }
    function refresh() {
        if (!panel.activeId.length) return
        const result = JSON.parse(panel.manager.sftp_action("queue_status", JSON.stringify({id: panel.activeId}), ""))
        queue = result.ok ? result.queue : {items: [], paused: false, waiting: 0}
    }
    function stateText(item) {
        const amount = panel.amountText(item.transferred_text, 0)
        if (item.state === "waiting") return "Waiting"
        if (item.state === "running") return amount + (item.total_text ? " / " + panel.amountText(item.total_text, 0) : "")
        if (item.state === "complete") return "Done · " + amount + (item.skipped ? " · " + item.skipped + " skipped" : "")
        if (item.state === "cancelled") return "Cancelled"
        return "Failed"
    }
    function stateColor(item) {
        return item.state === "failed" ? AppStyle.Theme.color("#f58080") : item.state === "complete" ? AppStyle.Theme.color("#9cdb7d") : item.state === "running" ? AppStyle.Theme.color("#ffe2a0") : AppStyle.Theme.color("#aaaaaa")
    }
    // Its share done, while it runs: none when the size is not known yet.
    function fraction(item) {
        const done = Number(item.transferred_text || 0), total = Number(item.total_text || 0)
        return total > 0 ? Math.min(1, done / total) : -1
    }
    Timer { interval: 500; repeat: true; running: view.visible; triggeredOnStart: true; onTriggered: view.refresh() }
    Connections { target: view.panel; function onActiveIdChanged() { view.refresh() } }
    onPanelChanged: refresh()
    // The panel can be narrow, so the title has a line of its own and the whole of it stays readable.
    UiLabel {
        Layout.fillWidth: true; Layout.leftMargin: 4; Layout.rightMargin: 4; elide: Text.ElideRight; font.bold: true; font.pixelSize: AppStyle.Typography.px(11)
        text: "Transfers" + (view.queue.waiting ? " · " + view.queue.waiting + " waiting" : "") + (view.queue.paused ? " · paused" : "")
    }
    UiLabel {
        objectName: "TransfersEmpty"
        visible: view.page && view.allItems.length === 0
        Layout.fillWidth: true; Layout.margins: 6; wrapMode: Text.WordWrap; textFormat: Text.PlainText; color: AppStyle.Theme.color("#aaaaaa")
        text: view.panel.activeId.length ? "No transfers on this tab's file connection yet. Uploads and downloads appear here as they run, and stay until you clear them." : "Select a tab with a file connection to see its transfers."
    }
    // Kept from this session's last connection: nothing runs until the person resumes.
    UiLabel {
        objectName: "restoredNote"
        visible: view.queue.paused && view.items.some(i => i.restored && i.state === "waiting")
        Layout.fillWidth: true; Layout.leftMargin: 4; Layout.rightMargin: 4; wrapMode: Text.WordWrap; textFormat: Text.PlainText; color: AppStyle.Theme.color("#aaaaaa"); font.pixelSize: AppStyle.Typography.px(10)
        text: "These transfers were left unfinished by this session's last connection. Connect, then Resume to run them; a file broken off partway continues where it stopped."
    }
    RowLayout {
        Layout.fillWidth: true; Layout.leftMargin: 4; Layout.rightMargin: 4; spacing: 3
        UiToolButton { text: view.queue.paused ? "Resume" : "Pause"; font.pixelSize: AppStyle.Typography.px(10); onClicked: view.act("queue_pause", {paused: !view.queue.paused}) }
        UiToolButton { text: "Clear"; font.pixelSize: AppStyle.Typography.px(10); ToolTip.visible: hovered; ToolTip.text: "Remove finished transfers from this list"; onClicked: view.act("queue_clear") }
        UiToolButton { text: "Stop all"; font.pixelSize: AppStyle.Typography.px(10); enabled: view.items.some(i => i.state === "waiting" || i.state === "running"); onClicked: view.act("queue_cancel_all") }

    }
    ListView {
        id: list
        objectName: "TransferList"
        // A share of the panel, scrolling beyond that, so that a long queue on a short screen leaves the files visible.
        // The same right edge as the buttons above and the whole-transfer bar below it in the file panel.
        Layout.fillWidth: true; Layout.rightMargin: 4; Layout.fillHeight: view.page; Layout.preferredHeight: view.page ? -1 : Math.min(contentHeight, Math.max(34, Math.min(132, view.panel.height * 0.16))); clip: true
        model: view.items
        boundsBehavior: Flickable.StopAtBounds
        delegate: RowLayout {
            required property var modelData
            width: list.width; spacing: 2
            Image { source: AppStyle.Theme.icon(modelData.direction); sourceSize.width: 14; sourceSize.height: 14; Layout.preferredWidth: 14; Layout.preferredHeight: 14; Layout.leftMargin: 4 }
            ColumnLayout {
                Layout.fillWidth: true; spacing: 0
                UiLabel { Layout.fillWidth: true; elide: Text.ElideMiddle; textFormat: Text.PlainText; text: modelData.label; font.pixelSize: AppStyle.Typography.px(11) }
                UiProgressBar {
                    objectName: "TransferProgress"
                    visible: modelData.state === "running"; Layout.fillWidth: true; Layout.preferredHeight: 5
                    from: 0; to: 1; indeterminate: view.fraction(modelData) < 0; value: Math.max(0, view.fraction(modelData))
                }
                UiLabel {
                    Layout.fillWidth: true; elide: Text.ElideRight; textFormat: Text.PlainText; text: view.stateText(modelData) + (modelData.state === "running" && view.fraction(modelData) >= 0 ? " · " + Math.round(view.fraction(modelData) * 100) + "%" : ""); color: view.stateColor(modelData); font.pixelSize: AppStyle.Typography.px(10)
                    ToolTip.visible: messageHover.containsMouse && modelData.message.length > 0; ToolTip.text: modelData.message
                    MouseArea { id: messageHover; anchors.fill: parent; hoverEnabled: true; acceptedButtons: Qt.NoButton }
                }
            }
            UiToolButton { visible: modelData.state === "waiting"; text: "▲"; font.pixelSize: AppStyle.Typography.px(9); ToolTip.visible: hovered; ToolTip.text: "Earlier"; onClicked: view.act("queue_shift", {item: modelData.id, earlier: true}) }
            UiToolButton { visible: modelData.state === "waiting"; text: "▼"; font.pixelSize: AppStyle.Typography.px(9); ToolTip.visible: hovered; ToolTip.text: "Later"; onClicked: view.act("queue_shift", {item: modelData.id, earlier: false}) }
            UiToolButton { visible: modelData.state === "failed" || modelData.state === "cancelled"; text: "↻"; font.pixelSize: AppStyle.Typography.px(10); ToolTip.visible: hovered; ToolTip.text: "Try again from the beginning"; onClicked: view.act("queue_retry", {item: modelData.id}) }
            UiToolButton { visible: modelData.state !== "running"; text: "×"; font.pixelSize: AppStyle.Typography.px(10); ToolTip.visible: hovered; ToolTip.text: "Remove from this list"; onClicked: view.act("queue_remove", {item: modelData.id}) }
        }
    }
}
