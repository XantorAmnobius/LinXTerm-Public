import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs as NativeDialogs
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The colours a person can give session tabs: each with its own name and colour, changed, added or
// removed here. Tabs are not coloured until a session or folder is given one.
UiDialog {
    id:dialog
    objectName:"tabColorsDialog"
    property var controller
    // Rows change in place, so that a field keeps the cursor while it is typed in.
    ListModel {id:draft}
    property string problem:""
    modal:true
    width:Math.min(560,(parent ? parent.width : 600)-40)
    title:"Manage tab colours"
    standardButtons:Dialog.Ok | Dialog.Cancel
    readonly property int most:32
    readonly property int count:draft.count
    function edit(){
        draft.clear();(controller.tabColors||[]).forEach(c=>draft.append({colourId:c.id,label:c.label,colour:c.color}))
        problem="";open()
    }
    function changed(index,field,value){draft.setProperty(index,field,value)}
    function add(){
        if(draft.count>=most){problem="LinXTerm keeps up to "+most+" tab colours.";return}
        const offered=[AppStyle.Theme.color("#1e88e5"),AppStyle.Theme.color("#8e24aa"),AppStyle.Theme.color("#fb8c00"),AppStyle.Theme.color("#00897b"),AppStyle.Theme.color("#6d4c41"),AppStyle.Theme.color("#546e7a")]
        draft.append({colourId:"",label:"New colour",colour:offered[draft.count%offered.length]})
    }
    function remove(index){draft.remove(index)}
    function colours(){const list=[];for(let i=0;i<draft.count;i++){const r=draft.get(i);list.push({id:r.colourId,label:r.label,color:r.colour})}return list}
    // Saving refuses an empty name or a colour that is not #rrggbb, and keeps the dialog open to fix it.
    function save(){
        const result=controller.action("tab_colors",{colors:colours()})
        if(!result.ok){problem=result.error;return false}
        problem="";return true
    }
    // The dialog closes after this; one that could not be saved opens again, with the reason.
    onAccepted:{if(!save())Qt.callLater(dialog.open)}
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa")
            text:"A session or folder takes one of these from Tab colour on its menu. A session without its own takes its folder's, and one without either is not coloured. Removing a colour leaves the tabs that had it uncoloured."}
        ListView {
            id:rows;objectName:"tabColorRows"
            Layout.fillWidth:true;Layout.preferredHeight:Math.min(contentHeight,320);clip:true
            model:draft;spacing:4
            delegate:RowLayout {
                required property string label
                required property string colour
                required property int index
                width:rows.width;spacing:AppStyle.Density.gap
                Rectangle {
                    objectName:"tabColorSwatch";Layout.preferredWidth:AppStyle.Density.height;Layout.preferredHeight:AppStyle.Density.height
                    radius:3;color:/^#[0-9a-fA-F]{6}$/.test(colour)?colour:"transparent";border.color:AppStyle.Theme.color("#d0d0d0")
                    MouseArea {anchors.fill:parent;cursorShape:Qt.PointingHandCursor;onClicked:{picker.row=index;picker.selectedColor=parent.color;picker.open()}}
                }
                UiTextField {objectName:"tabColorName";Layout.fillWidth:true;text:label;maximumLength:40;placeholderText:"Name";onTextEdited:dialog.changed(index,"label",text)}
                UiTextField {objectName:"tabColorValue";Layout.preferredWidth:90;text:colour;maximumLength:7;placeholderText:"#rrggbb";onTextEdited:dialog.changed(index,"colour",text.trim())}
                IconButton {symbol:"delete";display:AbstractButton.IconOnly;ToolTip.visible:hovered;ToolTip.text:"Remove this colour";onClicked:dialog.remove(index)}
            }
        }
        IconButton {objectName:"tabColorAdd";symbol:"add";text:"Add colour";enabled:dialog.count<dialog.most;onClicked:dialog.add()}
        UiLabel {visible:dialog.problem.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#ff9a8a");text:dialog.problem}
    }
    NativeDialogs.ColorDialog {
        id:picker
        property int row:-1
        title:"Tab colour"
        onAccepted:{
            const c=selectedColor
            const hex=v=>("0"+Math.round(v*255).toString(16)).slice(-2)
            if(row>=0)dialog.changed(row,"colour","#"+hex(c.r)+hex(c.g)+hex(c.b))
        }
    }
}
