import QtQuick
import QtQuick.Controls.Basic as Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.SpinBox {
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    id: control
    // A screen reader hears the label beside the box.
    property string nearLabel:""
    Accessible.name:nearLabel
    implicitHeight: AppStyle.Density.height; implicitWidth: Math.max(106,contentItem.implicitWidth+leftPadding+rightPadding)
    leftPadding: AppStyle.Density.height+3; rightPadding: AppStyle.Density.height+3; font.pixelSize:AppStyle.Typography.px(12)
    contentItem: TextInput {
        renderType:AppStyle.Typography.renderType
        text: control.displayText; font: control.font; color: control.palette.text
        selectionColor: control.palette.highlight; selectedTextColor: control.palette.highlightedText
        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
        Accessible.name:control.Accessible.name
        readOnly: !control.editable; validator: control.validator; inputMethodHints: control.inputMethodHints
    }
    up.indicator: Rectangle {
        x: control.mirrored ? 0 : control.width-width; height: control.height; implicitWidth: AppStyle.Density.height
        color: control.up.pressed ? AppStyle.Theme.color("#454d54") : AppStyle.Theme.color("#30363c"); border.color: control.up.hovered ? AppStyle.Theme.color("#91b8c9") : AppStyle.Theme.color("#515a62")
        UiText { anchors.centerIn: parent; text: "+"; color: control.palette.text; font: control.font }
    }
    down.indicator: Rectangle {
        x: control.mirrored ? control.width-width : 0; height: control.height; implicitWidth: AppStyle.Density.height
        color: control.down.pressed ? AppStyle.Theme.color("#454d54") : AppStyle.Theme.color("#30363c"); border.color: control.down.hovered ? AppStyle.Theme.color("#91b8c9") : AppStyle.Theme.color("#515a62")
        UiText { anchors.centerIn: parent; text: "−"; color: control.palette.text; font: control.font }
    }
    // The Basic style's frame takes the theme's corners.
    Component.onCompleted:{nearLabel=AppStyle.Typography.labelBefore(control,true) || AppStyle.Typography.groupOf(control);if(background && background.radius!==undefined)background.radius=Qt.binding(()=>AppStyle.Theme.radius("field",0))}
}
