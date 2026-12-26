import QtQuick
import QtQuick.Controls.Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A browser tab's address field. While someone types, it lists pages from the history
// and favorites that fit, and finishes the address begun. What is typed goes nowhere but to LinXTerm's own list.
UiTextField {
    id:field
    /// Where the list is drawn, over the page.
    property Item over:null
    /// What to offer for a text: {items, completion}, as browser_library's suggest gives it.
    property var suggest:function(text){return {items:[],completion:null}}
    property var forget:function(url){}
    /// The address of the page on show.
    property string shownAddress:""
    /// Left out while an agent's picture is taken: what it offers is not part of the page.
    property bool covered:false
    signal chosenAddress(string address)

    property var items:[]
    property var completion:null
    property int chosen:-1
    property bool listed:false
    // What the person typed, which the text goes back to from a row or a finished address.
    property string typed:""
    property string asked:""
    property bool typing:false
    property bool fresh:false

    selectByMouse:true
    placeholderText:"https://example.com"
    Accessible.name:"Web address"

    function offer(text,finish){
        const found=suggest(text)
        asked=text;items=found.items;completion=found.completion;chosen=-1;settle();listed=activeFocus && items.length>0
        if(finish && completion && completion.text.length>field.text.length && completion.text.startsWith(field.text)){
            const at=field.text.length
            field.text=completion.text
            // The cursor stays where the person types; what was added is selected, so typing goes over it.
            select(field.text.length,at)
        }
    }
    function closeList(){listed=false;chosen=-1}
    // Under the field, which the window's size and the buttons beside it can move.
    function settle(){if(over){const at=field.mapToItem(over,0,field.height+2);list.x=at.x;list.y=at.y}}
    onXChanged:if(listed)settle()
    onWidthChanged:if(listed)settle()
    function choose(index){
        chosen=index;text=index<0?typed:items[index].url
        if(index>=0)list.rows.positionViewAtIndex(index,ListView.Contain)
    }
    function openRow(index){const url=items[index].url;closeList();text=url;chosenAddress(url)}
    function removeRow(index){
        forget(items[index].url)
        const was=chosen;offer(asked,false)
        choose(Math.min(was,items.length-1))
    }
    // Return, or Go: the row chosen, the address LinXTerm finished, or what was typed.
    function commit(){
        const to=chosen>=0?items[chosen].url:completion && text===completion.text?completion.url:text
        closeList();chosenAddress(to)
    }
    onAccepted:commit()
    onTextEdited:{
        const finish=typing && cursorPosition===text.length
        typing=false;typed=text;offer(text,finish)
    }
    Keys.onPressed:function(event){
        // Only a character typed finishes an address: not one pasted, taken back or still being composed.
        const code=event.text.length===1?event.text.charCodeAt(0):0
        typing=code>=32 && code!==127
        if(event.key===Qt.Key_Down || event.key===Qt.Key_Up){
            if(!listed){typed=text;offer(text===shownAddress?"":text,false)}
            else{
                const step=event.key===Qt.Key_Down?1:-1,next=chosen+step
                choose(next<-1?items.length-1:next>=items.length?-1:next)
            }
            event.accepted=true
        }else if(event.key===Qt.Key_Escape && listed){closeList();text=typed;event.accepted=true}
        else if(event.key===Qt.Key_Escape && text!==shownAddress){text=shownAddress;selectAll();event.accepted=true}
        else if(event.key===Qt.Key_Delete && listed && chosen>=0 && items[chosen].visited && !selectedText.length){removeRow(chosen);event.accepted=true}
    }
    onActiveFocusChanged:{
        if(!activeFocus)closeList()
        else if(!text.length){typed="";offer("",false)}
    }
    // The first click takes the whole address, ready to be typed over; a drag keeps its own selection. The press
    // comes before the focus, and the field still places the cursor after it tells of the release.
    onPressed:{
        fresh=!activeFocus
        if(activeFocus && !text.length && !listed){typed="";offer("",false)}
    }
    onReleased:{if(fresh && !selectedText.length)Qt.callLater(takeAll);fresh=false}
    function takeAll(){if(activeFocus && !selectedText.length)selectAll()}

    Rectangle {
        id:list
        objectName:"BrowserSuggestions"
        readonly property alias rows:view
        readonly property real rowHeight:AppStyle.Density.rowHeight+4
        parent:field.over;z:50
        visible:field.listed && !field.covered
        // Wider than a narrow field, so that addresses can still be told apart.
        width:Math.max(field.width,parent?Math.min(560,parent.width-x-8):0)
        height:Math.min(field.items.length*rowHeight+2,parent?Math.max(rowHeight+2,parent.height-y-8):0)
        color:AppStyle.Theme.color("#26292c");border.color:AppStyle.Theme.color("#555555");border.width:1
        // The page below gets no wheel or clicks meant for the list.
        MouseArea {anchors.fill:parent;acceptedButtons:Qt.AllButtons;onWheel:function(wheel){wheel.accepted=true}}
        ListView {
            id:view
            anchors.fill:parent;anchors.margins:1;clip:true;model:field.items;boundsBehavior:Flickable.StopAtBounds
            delegate:Rectangle {
                id:row
                required property var modelData
                required property int index
                readonly property bool current:field.chosen===index
                objectName:"BrowserSuggestion"
                width:ListView.view.width;height:list.rowHeight
                color:current?AppStyle.Theme.color("#3d4a55"):hover.containsMouse?AppStyle.Theme.color("#2c3136"):"transparent"
                Accessible.role:Accessible.ListItem
                Accessible.name:(modelData.title.length?modelData.title+", ":"")+modelData.url
                Accessible.selected:current
                MouseArea {id:hover;anchors.fill:parent;hoverEnabled:true;onClicked:field.openRow(row.index)}
                Image {
                    id:mark;anchors.left:parent.left;anchors.leftMargin:8;anchors.verticalCenter:parent.verticalCenter
                    width:14;height:14;sourceSize:Qt.size(14,14);source:AppStyle.Theme.icon(row.modelData.favorite?"sessions":"clock")
                }
                UiLabel {
                    id:name;anchors.left:mark.right;anchors.leftMargin:8;anchors.verticalCenter:parent.verticalCenter
                    width:Math.min(implicitWidth,(row.width-70)*0.45);visible:text.length>0
                    text:row.modelData.title;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#e6e6e6")
                }
                UiLabel {
                    anchors.left:name.visible?name.right:mark.right;anchors.leftMargin:name.visible?12:8;anchors.right:remove.left;anchors.rightMargin:6;anchors.verticalCenter:parent.verticalCenter
                    text:row.modelData.url;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#91b8c9")
                }
                UiToolButton {
                    id:remove;objectName:"BrowserSuggestionRemove";anchors.right:parent.right;anchors.rightMargin:2;anchors.verticalCenter:parent.verticalCenter
                    implicitWidth:24;implicitHeight:AppStyle.Density.height-2;text:"×";focusPolicy:Qt.NoFocus;Accessible.name:"Remove from history"
                    visible:row.modelData.visited && (row.current || hover.containsMouse || hovered)
                    ToolTip.visible:hovered;ToolTip.delay:600;ToolTip.text:"Remove from history"
                    onClicked:field.removeRow(row.index)
                }
            }
            ScrollBar.vertical:ScrollBar {}
        }
    }
}
