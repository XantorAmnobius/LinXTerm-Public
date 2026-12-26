import QtQuick
import LinXTerm.Style 1.0 as AppStyle
// Where a web page is shown, as a Loader would show it; WebPages.qml says why it is not one.
FocusScope {
    id:place
    property var item:null
    signal loaded()
    function open(file,properties){
        clear()
        const page=AppStyle.WebPages.make(file,place,properties)
        if(!page)return false
        page.anchors.fill=place;item=page;loaded()
        return true
    }
    function clear(){const page=item;item=null;if(page){page.visible=false;page.destroy()}}
}
