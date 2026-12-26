import QtQuick
import QtQuick.Controls.Basic
import LinXTerm.Style 1.0 as AppStyle

UiButton {
    property string symbol: ""
    opacity: enabled ? 1 : 0.4
    // A button that shows only its symbol says its hint to a screen reader.
    Accessible.name: text.length ? text : ToolTip.text
    icon.source: symbol.length ? AppStyle.Theme.icon(symbol) : ""
    icon.color: "transparent"
    icon.width: 16
    icon.height: 16
}
