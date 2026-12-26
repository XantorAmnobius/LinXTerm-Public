import QtQuick
import QtQuick.Controls.Basic as Basic
import LinXTerm.Style 1.0 as AppStyle
Basic.Label {
    textFormat:Text.PlainText
    font.family:AppStyle.Typography.family
    font.pixelSize:AppStyle.Typography.size
    font.hintingPreference:AppStyle.Typography.hinting
    renderType:AppStyle.Typography.renderType
}
