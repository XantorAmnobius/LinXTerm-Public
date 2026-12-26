import QtQuick
import QtQuick.Controls.Basic as Basic
import QtQuick.Controls.impl as Impl
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
Basic.ToolButton {
    id:control
    contentItem:Impl.IconLabel {
        spacing:control.spacing;mirrored:control.mirrored;display:control.display;icon:control.icon
        text:AppStyle.Typography.plain(control.text);font:control.font
        color:control.visualFocus ? control.palette.highlight : control.palette.buttonText
    }
    // "×" is read out as a multiplication sign; it closes, so it is called Close.
    Accessible.name: text === "×" ? "Close" : text
    font.family:AppStyle.Typography.family
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    implicitHeight: AppStyle.Density.height
    implicitWidth: Math.max(AppStyle.Density.height, implicitContentWidth + leftPadding + rightPadding)
    leftPadding: AppStyle.Density.padding; rightPadding: AppStyle.Density.padding
    topPadding: 3; bottomPadding: 3; font.pixelSize:AppStyle.Typography.px(12)
    // The Basic style's frame takes the theme's corners and border width.
    Component.onCompleted:{if(background && background.radius!==undefined){background.radius=Qt.binding(()=>AppStyle.Theme.radius("button",0))}if(background && background.border && background.border.width!==undefined && "button"!=="field"){background.border.width=Qt.binding(()=>AppStyle.Theme.borderWidth)}}
}
