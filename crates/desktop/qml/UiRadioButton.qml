import QtQuick
import QtQuick.Controls.Basic as Basic
import QtQuick.Controls.impl as Impl
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.RadioButton {
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    id: control
    // A long label wraps onto more lines when the control is given a width; off, it
    // stays on one line as before.
    property bool wrap: false
    contentItem:Impl.CheckLabel {
        textFormat:Text.PlainText
        leftPadding:control.indicator && !control.mirrored ? control.indicator.width+control.spacing : 0
        rightPadding:control.indicator && control.mirrored ? control.indicator.width+control.spacing : 0
        text:control.text;font:control.font;color:control.palette.windowText;wrapMode:control.wrap ? Text.WordWrap : Text.NoWrap
    }
    implicitHeight: Math.max(AppStyle.Density.height, implicitContentHeight+6)
    padding: 3; spacing: 7; font.pixelSize:AppStyle.Typography.px(12)
    indicator: Rectangle {
        implicitWidth: AppStyle.Density.checkSize; implicitHeight: AppStyle.Density.checkSize; radius: width/2
        x: control.mirrored ? control.width-width-control.rightPadding : control.leftPadding; y: (control.height-height)/2
        color: AppStyle.Theme.color("#181b1e"); border.width: control.visualFocus ? 2 : 1; border.color: control.visualFocus ? AppStyle.Theme.color("#a1c9dc") : AppStyle.Theme.color("#8a959e")
        Rectangle { anchors.centerIn: parent; width: parent.width*.45; height: width; radius: width/2; visible: control.checked; color: AppStyle.Theme.color("#dce9ef") }
    }
}
