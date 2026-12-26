import QtQuick
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A theme's picture behind part of the window: the home screen, the sidebar, the tab bar or a
// terminal, falling back to the theme's window picture where it sets none (a terminal never takes
// the window's, and a part set to None shows none). Dimmed towards the colour behind it, so that
// what is in front stays readable. Fit shows the whole picture, Fill covers the part and cuts its
// edges, Tile repeats it and Centre puts it at its own size in the middle.
Item {
    id:backdrop
    /// home, sidebar, tabs or terminal.
    property string kind:""
    /// What the dimming fades towards: the surface the picture sits on.
    property color tint:AppStyle.Theme.window
    readonly property var chosen:AppStyle.Theme.picture(kind) || (kind!=="terminal"?AppStyle.Theme.picture("window"):null)
    readonly property var gradientOf:chosen && chosen.gradient?chosen.gradient:null
    visible:!!chosen && (gradientOf!==null || picture.status===Image.Ready)
    clip:true
    Image {
        id:picture
        objectName:"ThemeBackdrop-"+backdrop.kind
        anchors.fill:parent
        source:backdrop.chosen && backdrop.chosen.url?backdrop.chosen.url:""
        asynchronous:true;cache:true;smooth:true;mipmap:false
        // Decoded no larger than shown, so a large picture costs no more memory than the window.
        sourceSize:backdrop.chosen && backdrop.chosen.fit!=="tile" && backdrop.chosen.fit!=="centre"?Qt.size(Math.max(1,backdrop.width*Screen.devicePixelRatio),Math.max(1,backdrop.height*Screen.devicePixelRatio)):undefined
        fillMode:!backdrop.chosen?Image.Stretch:backdrop.chosen.fit==="fit"?Image.PreserveAspectFit:backdrop.chosen.fit==="tile"?Image.Tile:backdrop.chosen.fit==="centre"?Image.Pad:Image.PreserveAspectCrop
    }
    Rectangle {
        objectName:"ThemeGradient-"+backdrop.kind
        anchors.fill:parent;visible:backdrop.gradientOf!==null
        gradient:Gradient {
            orientation:backdrop.gradientOf && backdrop.gradientOf.horizontal?Gradient.Horizontal:Gradient.Vertical
            GradientStop {position:0;color:backdrop.gradientOf?backdrop.gradientOf.from:"transparent"}
            GradientStop {position:1;color:backdrop.gradientOf?backdrop.gradientOf.to:"transparent"}
        }
    }
    Rectangle {anchors.fill:parent;color:backdrop.tint;opacity:backdrop.chosen?backdrop.chosen.dim:0}
}
