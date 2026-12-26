import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Fun mode's settings: on or off, sound, the Konami code, an effect now and then,
// while a screen reader runs, and which effects may come. Each change is kept at once.
UiDialog {
    id:settingsDialog
    objectName:"FunSettings"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(680,parent ? parent.width-40 : 680)
    height:Math.min(implicitHeight,parent ? parent.height-40 : implicitHeight)
    title:"Fun mode settings"
    standardButtons:Dialog.NoButton
    required property var controller
    readonly property var s:controller.funData.settings || {}
    function set(change){return controller.funSet(change)}
    function allow(id,on){const off=(s.disabled || []).filter(d=>d!==id);set({disabled:on?off:off.concat([id])})}
    onOpened:controller.funLoad()
    // The whole page scrolls when it is taller than the window, at a large interface font.
    contentItem:ScrollView {id:page;clip:true;contentWidth:availableWidth
      ColumnLayout {width:page.availableWidth
        spacing:6
        UiCheckBox {objectName:"FunEnabled";wrap:true;Layout.fillWidth:true;text:"Fun mode is on";checked:settingsDialog.s.enabled===true
            onToggled:{if(checked && !settingsDialog.s.notice_seen){checked=false;settingsDialog.controller.funTurnOn()}else settingsDialog.set({enabled:checked})}}
        UiCheckBox {objectName:"FunSound";wrap:true;Layout.fillWidth:true;text:"Allow sound";checked:settingsDialog.s.sound===true;onToggled:settingsDialog.set({sound:checked})}
        UiCheckBox {objectName:"FunKonami";wrap:true;Layout.fillWidth:true;text:"The Konami code (↑ ↑ ↓ ↓ ← → ← → B A) starts one by chance";checked:settingsDialog.s.konami!==false;onToggled:settingsDialog.set({konami:checked})}
        UiCheckBox {objectName:"FunNowAndThen";wrap:true;Layout.fillWidth:true;text:"Effects come by themselves now and then, never while you type";checked:settingsDialog.s.now_and_then===true;onToggled:settingsDialog.set({now_and_then:checked})}
        // How many, and in how long.
        Flow {
            Layout.leftMargin:28;Layout.fillWidth:true;spacing:6;enabled:settingsDialog.s.now_and_then===true
            readonly property var limits:settingsDialog.controller.funData.limits || ({per_period:[1,12],period_hours:[1,24]})
            UiSpinBox {id:perPeriod;objectName:"FunPerPeriod";Accessible.name:"Effects in each period";from:parent.limits.per_period[0];to:parent.limits.per_period[1];value:settingsDialog.s.per_period || 1;onValueModified:settingsDialog.set({per_period:value})}
            UiLabel {text:(perPeriod.value===1?"time":"times")+" at random, every";height:perPeriod.height;verticalAlignment:Text.AlignVCenter}
            UiSpinBox {id:periodHours;objectName:"FunPeriodHours";Accessible.name:"Hours in a period";from:parent.limits.period_hours[0];to:parent.limits.period_hours[1];value:settingsDialog.s.period_hours || 1;onValueModified:settingsDialog.set({period_hours:value})}
            UiLabel {text:periodHours.value===1?"hour":"hours";height:periodHours.height;verticalAlignment:Text.AlignVCenter}
        }
        UiLabel {Layout.leftMargin:28;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11);enabled:settingsDialog.s.now_and_then===true
            text:"Each period is cut into that many equal parts, with one effect at a random moment in each. One due while you type, or while the window is not in front, waits a minute or two."}
        UiCheckBox {objectName:"FunWithReader";wrap:true;Layout.fillWidth:true;text:"Those that come by themselves come while a screen reader runs too";checked:settingsDialog.s.with_screen_reader===true;onToggled:settingsDialog.set({with_screen_reader:checked})}
        UiLabel {text:"Effects that may come";font.bold:true;Layout.topMargin:6}
        GridLayout {
            columns:2;Layout.fillWidth:true;columnSpacing:12
            Repeater {
                model:settingsDialog.controller.funData.effects || []
                delegate:UiCheckBox {
                    required property var modelData
                    objectName:"FunEffect-"+modelData.id;text:modelData.name;Layout.fillWidth:true;wrap:true
                    checked:!(settingsDialog.s.disabled || []).includes(modelData.id)
                    onToggled:settingsDialog.allow(modelData.id,checked)
                    ToolTip.visible:hovered;ToolTip.delay:700;ToolTip.text:modelData.about
                }
            }
        }
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11)
            text:"Press Esc or click the hint to stop. With Hammer, left-click to strike and right-click to stop. Nothing starts while an agent's request waits for you."}
        RowLayout {
            Layout.fillWidth:true
            UiButton {objectName:"FunNoticeAgain";text:"Show the notice again";enabled:settingsDialog.s.notice_seen===true;onClicked:settingsDialog.set({notice_seen:false})}
            Item {Layout.fillWidth:true}
            UiButton {text:"Close";onClicked:settingsDialog.close()}
        }
      }
    }
}
