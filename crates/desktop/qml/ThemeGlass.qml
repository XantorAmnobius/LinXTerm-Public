import QtQuick
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Glass behind a menu or dialog: what the window shows behind it, blurred, under the frame's
// see-through colour. The blur is Qt's MultiEffect, which needs Qt 6.5 or later and the graphics
// card: it is made when the theme asks for it and can be, and otherwise the frame is see-through
// only. The window names the item to blur, which never holds menus or dialogs, so the glass never
// shows itself.
Item {
    id:glass
    property real radius:0
    anchors.fill:parent
    z:-1
    readonly property Item source:Window.window && Window.window.glassSource!==undefined?Window.window.glassSource:null
    readonly property bool wanted:AppStyle.Theme.blur>0 && source!==null && GraphicsInfo.api!==GraphicsInfo.Software
    property var effect:null
    property bool blurred:effect!==null
    clip:true
    ShaderEffectSource {
        id:behind;objectName:"ThemeGlassBehind"
        anchors.fill:parent;visible:false
        sourceItem:glass.wanted?glass.source:null
        live:glass.wanted && glass.visible
        sourceRect:{
            if(!glass.wanted || !glass.visible)return Qt.rect(0,0,0,0)
            // mapToItem is not watched by the binding, so it names what moves the glass: the frame,
            // the menu or dialog holding it, and the part of the window it shows. Otherwise the picture
            // stayed where the dialog first opened (at the window's top left corner, before it was
            // centred, showing the toolbar) and did not follow a dialog that was moved.
            const frame=glass.parent,holder=frame?frame.parent:null,source=glass.source
            void((holder?holder.x+holder.y+holder.width+holder.height+holder.scale:0)+(frame?frame.x+frame.y:0)+source.x+source.y+source.width+source.height)
            const at=glass.mapToItem(source,0,0)
            return Qt.rect(at.x,at.y,glass.width,glass.height)
        }
    }
    function make(){
        if(!wanted || effect)return
        try{
            effect=Qt.createQmlObject('import QtQuick; import QtQuick.Effects; MultiEffect {anchors.fill:parent;blurEnabled:true;blur:1.0}',glass,"ThemeGlassBlur")
            effect.source=behind
            effect.blurMax=Qt.binding(()=>AppStyle.Theme.blur)
        }catch(error){effect=null}
    }
    onWantedChanged:{if(wanted)make();else if(effect){effect.destroy();effect=null}}
    Component.onCompleted:make()
}
