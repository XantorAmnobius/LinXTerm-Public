import QtQuick
import LinXTerm.Style 1.0 as AppStyle
Item {
    id:symbol
    property string folderColor:AppStyle.Theme.color("#D4AF57")
    property string iconName:"folder"
    implicitWidth:22;implicitHeight:22
    onFolderColorChanged:shape.requestPaint()
    Canvas {id:shape;anchors.fill:parent
        onPaint:{const c=getContext("2d");c.reset();c.scale(width/24,height/24);c.fillStyle=symbol.folderColor;c.beginPath();c.moveTo(2,6);c.lineTo(9,6);c.lineTo(11,8);c.lineTo(22,8);c.lineTo(22,20);c.lineTo(2,20);c.closePath();c.fill();c.strokeStyle=AppStyle.Theme.color("#151515");c.lineWidth=.8;c.stroke()}
    }
    Image {visible:symbol.iconName!=="folder";anchors.right:parent.right;anchors.bottom:parent.bottom;width:Math.round(parent.width*.67);height:width;source:AppStyle.Theme.icon(symbol.iconName);sourceSize:Qt.size(24,24)}
}
