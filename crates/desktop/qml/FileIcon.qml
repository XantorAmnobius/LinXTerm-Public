import QtQuick
import LinXTerm.Style 1.0 as AppStyle

/// The icon of a file's type in a file list. A link shows what it is named after, with an arrow over it.
/// Qt keeps each drawing once, however many rows show it.
Image {
    id:icon
    property var manager
    property string name:""
    /// "directory", "file", "link", "other", or "parent" for the row that leads up.
    property string kind:"file"
    /// The rights, as "-rwxr-xr-x", or nothing.
    property string access:""
    readonly property string symbol:kind==="parent"?"parent":manager?manager.file_icon(name,kind,access):"document"
    width:16;height:16
    sourceSize:Qt.size(16,16)
    source:AppStyle.Theme.icon(symbol)
    Image {
        visible:icon.kind==="link" && icon.symbol!=="file-shortcut"
        anchors.fill:parent;sourceSize:icon.sourceSize
        source:visible?AppStyle.Theme.icon("file-link"):""
    }
}
