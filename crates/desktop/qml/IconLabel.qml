import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import LinXTerm.Style 1.0 as AppStyle

Item {
    id: root
    property string symbol: ""
    property alias text: caption.text
    property alias font: caption.font
    property alias color: caption.color
    property alias elide: caption.elide
    implicitWidth: artwork.width + 6 + caption.implicitWidth
    implicitHeight: Math.max(16, caption.implicitHeight)
    opacity: enabled ? 1 : 0.4
    Image {
        id: artwork
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
        width: 16; height: 16
        source: root.symbol.length ? AppStyle.Theme.icon(root.symbol) : ""
        sourceSize: Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(height * Screen.devicePixelRatio))
        fillMode: Image.PreserveAspectFit
    }
    UiLabel {
        id: caption
        width: Math.max(0,root.width-artwork.width-6)
        anchors.left: artwork.right
        anchors.leftMargin: 6
        anchors.verticalCenter: parent.verticalCenter
        textFormat: Text.PlainText
        color: AppStyle.Theme.color("#dedede")
    }
}
