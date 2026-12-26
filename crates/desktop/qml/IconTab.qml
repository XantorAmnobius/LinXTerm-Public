import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls.impl as Impl
import LinXTerm.Style 1.0 as AppStyle

TabButton {
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    id: control
    implicitHeight:AppStyle.Density.height+4
    font.pixelSize:AppStyle.Typography.px(12)
    property string symbol: ""
    icon.source: symbol.length ? AppStyle.Theme.icon(symbol) : ""
    icon.color: "transparent"
    icon.width: 16
    icon.height: 16
    palette.buttonText: enabled ? AppStyle.Theme.color("#ededed") : AppStyle.Theme.color("#888888")
    palette.windowText: enabled ? AppStyle.Theme.color("#ededed") : AppStyle.Theme.color("#888888")
    palette.brightText: enabled ? AppStyle.Theme.color("#ededed") : AppStyle.Theme.color("#888888")
    contentItem:Impl.IconLabel {
        spacing:control.spacing;mirrored:control.mirrored;display:control.display;icon:control.icon
        text:AppStyle.Typography.plain(control.text);font:control.font
        color:control.checked ? control.palette.windowText : control.palette.brightText
    }
    background: Rectangle {
        color: control.checked ? AppStyle.Theme.color("#41474d") : control.hovered ? AppStyle.Theme.color("#353a3f") : AppStyle.Theme.color("#292c30")
        border.color: control.checked ? AppStyle.Theme.edgeOf("tabEdge", AppStyle.Theme.color("#8b9aa6")) : AppStyle.Theme.color("#565b61")
        radius: AppStyle.Theme.radius("tab",0); border.width: AppStyle.Theme.borderWidth
    }
}
