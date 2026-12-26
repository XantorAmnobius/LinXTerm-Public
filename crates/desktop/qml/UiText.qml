import QtQuick
import LinXTerm.Style 1.0 as AppStyle
Text {
    textFormat:Text.PlainText
    font.family:AppStyle.Typography.family
    font.pixelSize:AppStyle.Typography.size
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    renderType:AppStyle.Typography.renderType
}
