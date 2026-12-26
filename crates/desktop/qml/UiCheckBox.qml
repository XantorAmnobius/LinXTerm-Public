import QtQuick
import QtQuick.Controls.Basic as Basic
import QtQuick.Controls.impl as Impl
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.CheckBox {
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
    implicitHeight: Math.max(AppStyle.Density.height, implicitContentHeight + topPadding + bottomPadding)
    spacing: 7; padding: 3; font.pixelSize:AppStyle.Typography.px(12)
    onEnabledChanged: checkCanvas.requestPaint()
    indicator: Rectangle {
        implicitWidth: AppStyle.Density.checkSize; implicitHeight: AppStyle.Density.checkSize
        x: control.mirrored ? control.width - width - control.rightPadding : control.leftPadding
        y: (control.height-height)/2
        color: control.down ? AppStyle.Theme.color("#39434b") : AppStyle.Theme.color("#181b1e")
        border.width: control.visualFocus ? 2 : 1
        border.color: control.visualFocus ? AppStyle.Theme.color("#a1c9dc") : control.enabled ? AppStyle.Theme.color("#8a959e") : AppStyle.Theme.color("#4a5055")
        radius: Math.min(6, AppStyle.Theme.radius("field",2))
        Canvas {
            id: checkCanvas
            anchors.fill: parent; visible: control.checkState !== Qt.Unchecked
            onWidthChanged: requestPaint(); onHeightChanged: requestPaint()
            Connections { target: control; function onCheckStateChanged(){checkCanvas.requestPaint()} }
            onPaint: {
                const c=getContext("2d");c.reset();c.strokeStyle=control.enabled ? AppStyle.Theme.color("#e5edf1") : AppStyle.Theme.color("#71797e");c.lineWidth=2;c.lineCap="round";c.lineJoin="round";c.beginPath()
                if(control.checkState === Qt.PartiallyChecked){c.moveTo(width*.25,height*.5);c.lineTo(width*.75,height*.5)}
                else{c.moveTo(width*.22,height*.52);c.lineTo(width*.43,height*.73);c.lineTo(width*.8,height*.28)}
                c.stroke()
            }
        }
    }
}
