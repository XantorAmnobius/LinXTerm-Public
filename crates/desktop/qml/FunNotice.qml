import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The notice before Fun mode is turned on: what it is, that all of it is fake, how
// to stop it, and that it may play sounds, with Allow sound and Don't show again.
UiDialog {
    id:notice
    objectName:"FunNotice"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(560,parent ? parent.width-40 : 560)
    height:Math.min(implicitHeight,parent ? parent.height-40 : implicitHeight)
    title:"Fun mode"
    standardButtons:Dialog.NoButton
    required property var controller
    function accept(){controller.funSet({enabled:true,sound:allowSound.checked,notice_seen:dontShow.checked});close()}
    onOpened:{allowSound.checked=controller.funData.settings.sound===true;dontShow.checked=false}
    contentItem:ScrollView {id:page;clip:true;contentWidth:availableWidth
      ColumnLayout {width:page.availableWidth
        spacing:10
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:"Choose a joke from Tools › Fun mode or let one come by chance. Try Melting terminal, Molten steel, Falling code, Character collapse, Hammer, Fake virus, Calm computer, 1337 speak, Dial-up modem, Retro CRT, 42 or IT jokes."}
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;font.bold:true
            text:"All of it is fake. Nothing touches your sessions, connections or files, or an agent's work, and nothing starts while an agent's request waits for you."}
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:"Press Esc or click the hint to stop. With Hammer, left-click to break the glass and right-click to stop. A click ends any other effect. Sounds play only if you allow them. Effects stay still if your system asks for less motion."}
        UiCheckBox {id:allowSound;objectName:"FunAllowSound";text:"Allow sound"}
        UiCheckBox {id:dontShow;objectName:"FunDontShow";text:"Don't show again"}
        RowLayout {
            Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            UiButton {objectName:"FunNotNow";text:"Not now";onClicked:notice.close()}
            UiButton {objectName:"FunTurnOn";text:"Turn on Fun mode";onClicked:notice.accept()}
        }
      }
    }
}
