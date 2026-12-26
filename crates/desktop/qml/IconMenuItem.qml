import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls.impl as Impl
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A menu row as every LinXTerm menu draws it: an icon by its symbol's name, compact height and the
// interface's small text.
MenuItem {
    id:control
    property string symbol: ""
    contentItem:Impl.IconLabel {
        readonly property real arrowPadding:control.subMenu && control.arrow ? control.arrow.width+control.spacing : 0
        readonly property real indicatorPadding:control.checkable && control.indicator ? control.indicator.width+control.spacing : 0
        leftPadding:control.mirrored ? arrowPadding : indicatorPadding;rightPadding:control.mirrored ? indicatorPadding : arrowPadding
        spacing:control.spacing;mirrored:control.mirrored;display:control.display;alignment:Qt.AlignLeft;icon:control.icon
        text:AppStyle.Typography.plain(control.text);font:control.font;color:control.palette.windowText
    }
    opacity: enabled ? 1 : 0.4
    icon.source: symbol.length ? AppStyle.Theme.icon(symbol) : action ? action.icon.source : ""
    icon.color: "transparent"; icon.width:16; icon.height:16
    implicitHeight:AppStyle.Density.rowHeight; height:AppStyle.Density.rowHeight
    topPadding:3; bottomPadding:3; leftPadding:8; rightPadding:10
    font.pixelSize:AppStyle.Typography.px(11)
}
