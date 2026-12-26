import QtQuick
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A soft shadow under a menu or dialog, as deep as the theme says: rings of fading darkness drawn
// behind the frame (z below it), which need no graphics effects, so they work with every Qt and
// with software drawing.
Item {
    id:shadow
    property real radius:0
    anchors.fill:parent
    z:-2
    visible:AppStyle.Theme.shadowDepth>0
    readonly property int depth:AppStyle.Theme.shadowDepth
    Repeater {
        model:shadow.depth>0?6:0
        Rectangle {
            required property int index
            readonly property real step:shadow.depth/6
            x:-step*(index+1)*0.6;y:-step*(index+1)*0.6+shadow.depth*0.35
            width:shadow.width+2*step*(index+1)*0.6;height:shadow.height+2*step*(index+1)*0.6
            radius:shadow.radius+step*(index+1)*0.6
            color:"transparent";border.width:Math.max(1,step*0.6)
            border.color:Qt.rgba(0,0,0,0.10*(6-index)/6)
        }
    }
}
