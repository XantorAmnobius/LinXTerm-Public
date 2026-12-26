import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

UiDialog {
    component PlainLabel: UiLabel { textFormat: Text.PlainText }
    id: editor
    title: "Macro edition"
    modal: true
    width: Math.min(parent.width - 40, 790)
    height: Math.min(parent.height - 40, 580)
    anchors.centerIn: parent
    standardButtons: Dialog.NoButton
    property var draft: ({id:"",name:"",hotkey:"",steps:[]})
    property string error: ""
    property var hotkeys: ["<none>"].concat(Array.from({length:12}, (_,i) => "Ctrl+Shift+F" + (i+1)))
    signal saveRequested(var item)
    // Its palette is the window's, from LinXTerm's theme.
    function edit(item) {
        draft = JSON.parse(JSON.stringify(item)); error = ""; macroName.text = draft.name
        hotkey.currentIndex = Math.max(0, hotkeys.indexOf(draft.hotkey || "<none>"))
        steps.currentIndex = draft.steps.length ? 0 : -1; open()
    }
    function describe(step) {
        if (step.kind === "paste") return "Paste: " + step.text.replace(/\r/g,"\\r").replace(/\n/g,"\\n")
        if (step.kind === "text") return "Text: " + step.text.replace(/\r/g,"\\r").replace(/\n/g,"\\n")
        if (step.kind === "key") return step.key
        if (step.kind === "sleep") return "SLEEP=" + step.ms + " ms"
        return (step.wildcard ? "Wait for pattern: " : "Wait for text: ") + step.pattern + " (" + step.timeout_ms + " ms)" + (step.continue_on_timeout ? " · Continue on timeout" : "")
    }
    function setSteps(items) { draft = Object.assign({},draft,{steps:items}) }
    function stepDialog(index, inserting) {
        lineEditor.index = index; lineEditor.inserting = inserting
        const step = inserting ? {kind:"text",text:"",delay_ms:0} : draft.steps[index]
        kind.currentIndex = step.kind === "paste" ? 0 : ["text","key","sleep","wait"].indexOf(step.kind)
        pasteMode.checked = step.kind === "paste"
        stepValue.text = step.text || step.key || step.pattern || ""
        delay.value = step.kind === "sleep" ? step.ms : (step.delay_ms || 0)
        waitTimeout.value = step.timeout_ms || 30000
        continueOnTimeout.checked = step.continue_on_timeout===true
        wildcardWait.checked = step.wildcard===true
        lineEditor.open()
    }
    contentItem: ColumnLayout {
        spacing:AppStyle.Density.gap
        RowLayout { PlainLabel { text: "Name" } UiTextField { id: macroName; Layout.fillWidth: true; implicitHeight:AppStyle.Density.height; topPadding:4; bottomPadding:4; selectByMouse: true; maximumLength: 120 } }
        RowLayout {
            Layout.fillWidth: true; Layout.fillHeight: true; spacing: 18
            ListView {
                id: steps; Layout.fillWidth: true; Layout.fillHeight: true; Layout.minimumWidth:220; Layout.preferredWidth:350; clip: true
                model: editor.draft.steps
                delegate: ItemDelegate {
                    id:stepEntry
                    required property var modelData; required property int index
                    width: steps.width;Accessible.name:AppStyle.Typography.textsIn(contentItem); height:Math.max(30,AppStyle.Density.rowHeight); highlighted: steps.currentIndex === index
                    contentItem:Row {
                        spacing:7
                        Image { width:16; height:16; anchors.verticalCenter:parent.verticalCenter; source:AppStyle.Theme.icon((stepEntry.modelData.kind === "key" ? "keyboard" : stepEntry.modelData.kind === "sleep" || stepEntry.modelData.kind === "wait" ? "clock" : stepEntry.modelData.kind === "paste" ? "paste" : "terminal")); sourceSize:Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(height * Screen.devicePixelRatio)) }
                        PlainLabel { width:steps.width-47; text:stepEntry.text; color:AppStyle.Theme.color("#dedede"); font:stepEntry.font; elide:Text.ElideRight; anchors.verticalCenter:parent.verticalCenter }
                    }
                    background:Rectangle { color:stepEntry.highlighted ? AppStyle.Theme.color("#3d515e") : stepEntry.hovered ? AppStyle.Theme.color("#2b3034") : "transparent"; border.color:stepEntry.activeFocus ? AppStyle.Theme.color("#91b8c9") : "transparent" }
                    text: editor.describe(modelData); font.family: Qt.platform.os === "windows" ? "Consolas" : "DejaVu Sans Mono"
                    onClicked: steps.currentIndex = index
                    onDoubleClicked: editor.stepDialog(index,false)
                }
                ScrollBar.vertical: ScrollBar {}
                PlainLabel { anchors.centerIn: parent; visible: !editor.draft.steps.length; text: "Add a step to begin"; color: AppStyle.Theme.color("#a0a0a0") }
            }
            ColumnLayout {
                Layout.preferredWidth:185; Layout.minimumWidth:185; Layout.maximumWidth:185
                IconButton { symbol:"edit"; text:"Edit selected line"; implicitHeight:AppStyle.Density.height; Layout.fillWidth: true; enabled: steps.currentIndex >= 0; onClicked: editor.stepDialog(steps.currentIndex,false) }
                IconButton { symbol:"insert-above"; text:"Insert new line above"; implicitHeight:AppStyle.Density.height; Layout.fillWidth: true; onClicked: editor.stepDialog(Math.max(0,steps.currentIndex),true) }
                IconButton { symbol:"insert-below"; text:"Insert new line below"; implicitHeight:AppStyle.Density.height; Layout.fillWidth: true; onClicked: editor.stepDialog(steps.currentIndex + 1,true) }
                IconButton { symbol:"delete"; text:"Delete line"; implicitHeight:AppStyle.Density.height; Layout.fillWidth: true; enabled: steps.currentIndex >= 0; onClicked: { const items = editor.draft.steps.slice(); items.splice(steps.currentIndex,1); editor.setSteps(items); steps.currentIndex = Math.min(steps.currentIndex,items.length-1) } }
                Item { height: 18 }
                PlainLabel { text: "Playback uses the terminal selected when you press Execute.\n\nWait searches its live screen. Sleep and typing delays are in milliseconds."; Layout.fillWidth: true; wrapMode: Text.WordWrap; color: AppStyle.Theme.color("#a0a0a0"); font.pixelSize:AppStyle.Typography.px(11) }
            }
        }
        RowLayout { IconLabel { symbol:"keyboard"; text:"Start this macro using hotkey" } UiComboBox { id: hotkey; model: editor.hotkeys; Layout.fillWidth: true } }
        PlainLabel { text: "Ctrl+Space opens the saved-macros menu while the terminal has focus."; color: AppStyle.Theme.color("#a0a0a0"); font.pixelSize:AppStyle.Typography.px(11) }
        PlainLabel { visible: editor.error.length > 0; text: editor.error; color: AppStyle.Theme.color("#e0b26d"); wrapMode: Text.WordWrap; Layout.fillWidth: true }
        RowLayout { Layout.alignment: Qt.AlignHCenter; spacing: 30
            IconButton { symbol:"accept"; text:"OK"; onClicked: editor.saveRequested(Object.assign({},editor.draft,{name:macroName.text,hotkey:hotkey.currentIndex > 0 ? hotkey.currentText : ""})) }
            IconButton { symbol:"cancel"; text:"Cancel"; onClicked: editor.close() }
        }
    }
    UiDialog {
        id: lineEditor; anchors.centerIn: parent; width: Math.min(editor.width - 35, 520); height: 390
        modal: true; title: "Macro line"; standardButtons: Dialog.Ok | Dialog.Cancel
        property int index: 0; property bool inserting: true
        contentItem: ColumnLayout {
            UiComboBox { id: kind; model: ["Text","Key press","Sleep","Wait for pattern"]; Layout.fillWidth: true }
            ScrollView { Layout.fillWidth: true; Layout.fillHeight: true; visible: kind.currentIndex !== 2
                TextArea { id: stepValue; selectByMouse: true; wrapMode: TextEdit.Wrap; textFormat: TextEdit.PlainText; placeholderText: kind.currentIndex === 1 ? "Return, Up, Ctrl+C, F1..." : kind.currentIndex === 3 ? (wildcardWait.checked ? "Example: Ready on * port" : "Text to wait for") : "Text to type" }
            }
            UiCheckBox { id:pasteMode; text:"Send text as a single paste"; visible:kind.currentIndex === 0 }
            RowLayout { visible: (kind.currentIndex === 0 && !pasteMode.checked) || kind.currentIndex === 2; PlainLabel { text: kind.currentIndex === 2 ? "Sleep" : "Delay between characters" } UiSpinBox { id: delay; from: 0; to: kind.currentIndex === 2 ? 3600000 : 1000; editable: true } PlainLabel { text: "ms" } }
            RowLayout { visible: kind.currentIndex === 3; PlainLabel { text: "Timeout" } UiSpinBox { id: waitTimeout; from:100; to:300000; stepSize:100; value:30000; editable:true } PlainLabel { text:"ms" } }
            UiCheckBox { id:continueOnTimeout; text:"Continue if the text does not appear"; visible:kind.currentIndex===3 }
            UiCheckBox { id:wildcardWait; text:"Let * match any text on the same line"; visible:kind.currentIndex===3 }
            PlainLabel { text: "Supported keys: Return, Tab, Backspace, Escape, arrows, Home/End, PageUp/PageDown, Delete/Insert, F1-F12, Ctrl+A-Z, Alt+character."; visible: kind.currentIndex === 1; wrapMode: Text.WordWrap; Layout.fillWidth: true; font.pixelSize:AppStyle.Typography.px(11); color: AppStyle.Theme.color("#aaaaaa") }
        }
        onAccepted: {
            const step = kind.currentIndex === 0 ? (pasteMode.checked ? {kind:"paste",text:stepValue.text} : {kind:"text",text:stepValue.text,delay_ms:delay.value})
                : kind.currentIndex === 1 ? {kind:"key",key:stepValue.text.trim()}
                : kind.currentIndex === 2 ? {kind:"sleep",ms:delay.value}
                : Object.assign({kind:"wait",pattern:stepValue.text,timeout_ms:waitTimeout.value},
                                continueOnTimeout.checked ? {continue_on_timeout:true} : {},
                                wildcardWait.checked ? {wildcard:true} : {})
            const items = editor.draft.steps.slice(); items.splice(index,inserting ? 0 : 1,step); editor.setSteps(items); steps.currentIndex = index
        }
    }
}
