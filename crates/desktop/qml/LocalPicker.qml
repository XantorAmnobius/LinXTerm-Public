import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// LinXTerm's own picker for files and folders on this computer, in the window's style rather than
// the system's dialog, for the file panel's uploads and downloads and, through UiFileDialog, every
// other file LinXTerm opens or saves. Places on the left, the folder's items on the right, as the
// file panel lists a remote folder. It only reads folders: what is chosen goes back to the caller,
// which does the rest. System dialog… opens the system's own.
UiDialog {
    id:picker
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    property var manager
    // "files": files and folders to upload; "open": one file; "folder": a folder to download into;
    // "save": a file name.
    property string mode:"files"
    // Kinds of file to show, as "Themes (*.zip)"; the first is shown first. Folders always show.
    property var nameFilters:[]
    property int filterIndex:0
    // Added to a name saved without one, as "json".
    property string defaultSuffix:""
    property string acceptText:"Choose"
    property string suggestedName:""
    // Where a first pick starts: one of the places, such as Home or Downloads.
    property string startPlace:"Home"
    property alias nameText:nameField.text
    property string folder:""
    property var listing:({entries:[]})
    property var places:[]
    property string problem:""
    property bool showHidden:false
    property var selection:[]
    property string anchorName:""
    property bool replaceAsked:false
    signal picked(var paths)
    signal systemRequested()
    readonly property bool windows:Qt.platform.os==="windows"
    // The patterns of the kind chosen, as regular expressions; none shows every file.
    function patterns(filter){
        const found=String(filter || "").match(/\(([^)]*)\)/)
        const globs=(found?found[1]:String(filter || "")).split(/[\s;]+/).filter(g=>g.length)
        if(!globs.length || globs.includes("*") || globs.includes("*.*"))return []
        return globs.map(g=>new RegExp("^"+g.replace(/[.+^${}()|[\]\\]/g,"\\$&").replace(/\*/g,".*").replace(/\?/g,".")+"$","i"))
    }
    readonly property var activePatterns:patterns(nameFilters[filterIndex])
    readonly property var shown:(listing.entries || []).filter(e=>(showHidden || !e.hidden) && (e.folder || !activePatterns.length || activePatterns.some(p=>p.test(e.name))))
    readonly property string separator:windows?"\\":"/"

    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(780,parent ? parent.width-40 : 780);height:Math.min(540,parent ? parent.height-40 : 540)
    standardButtons:Dialog.NoButton

    function join(base,name){return base.replace(/[\\\/]+$/,"")+separator+name}
    function call(name,payload){return JSON.parse(manager.action(name,JSON.stringify(payload)))}
    function go(path){
        const result=call("local_list",{path:path})
        if(!result.ok){problem=result.error;return false}
        if(result.value.problem){problem=result.value.problem;return false}
        listing=result.value;folder=listing.path;pathField.text=folder;selection=[];anchorName="";problem=listing.truncated?"Only the first 20,000 items are shown.":"";replaceAsked=false
        list.currentIndex=-1
        return true
    }
    // Opens where it was last, or in the home folder.
    function show(){
        const placesResult=call("local_places",{});places=placesResult.ok?placesResult.value:[]
        // A first transfer starts in the usual place for it: Downloads to download into, Home to upload from.
        if(!folder.length){const usual=places.find(p=>p.name===picker.startPlace);if(usual)folder=usual.path}
        if(!go(folder) && !go(""))return
        nameField.text=suggestedName;replaceAsked=false
        open()
        if(mode==="save"){nameField.forceActiveFocus();nameField.select(0,Math.max(0,suggestedName.lastIndexOf(".")>0?suggestedName.lastIndexOf("."):suggestedName.length))}
        else list.forceActiveFocus()
    }
    function up(){if(listing.parent)go(listing.parent)}
    function entry(name){return shown.find(e=>e.name===name)}
    function selectable(e){return mode==="files" || (mode==="folder" && e.folder) || ((mode==="save" || mode==="open") && !e.folder)}
    function click(name,modifiers){
        const e=entry(name);if(!e || !selectable(e))return
        if(mode==="save"){selection=[name];nameField.text=name;replaceAsked=false;return}
        if(mode!=="files" || !(modifiers & (Qt.ControlModifier|Qt.ShiftModifier))){selection=[name];anchorName=name;return}
        if(modifiers & Qt.ShiftModifier){
            const names=shown.filter(selectable).map(x=>x.name),from=names.indexOf(anchorName),to=names.indexOf(name)
            selection=from<0?[name]:names.slice(Math.min(from,to),Math.max(from,to)+1);return
        }
        selection=selection.includes(name)?selection.filter(n=>n!==name):selection.concat([name]);anchorName=name
    }
    function activate(name){
        const e=entry(name);if(!e)return
        if(e.folder){go(join(folder,name));return}
        if(mode==="files" || mode==="open"){selection=[name];accept_()}
        else if(mode==="save"){nameField.text=name;accept_()}
    }
    readonly property bool ready:mode==="folder" || ((mode==="files" || mode==="open") && selection.length>0) || (mode==="save" && validName(nameField.text))
    function validName(name){return name.length>0 && name!=="." && name!==".." && !/[\\\/\u0000]/.test(name) && !(windows && /[<>:"|?*]/.test(name))}
    function accept_(){
        problem=""
        if(mode==="folder"){
            const chosen=selection.length===1 && (entry(selection[0]) || {}).folder?join(folder,selection[0]):folder
            close();picked([chosen]);return
        }
        if(mode==="files" || mode==="open"){if(!selection.length)return;const paths=selection.map(n=>join(folder,n));close();picked(paths);return}
        let name=nameField.text.trim()
        // A name without a kind of its own gets the one asked for.
        if(defaultSuffix.length && validName(name) && name.indexOf(".")<0)name+="."+defaultSuffix.replace(/^\./,"")
        if(!validName(name)){problem="Enter a file name, without slashes.";return}
        const path=join(folder,name),there=call("local_exists",{path:path})
        if(there.ok && there.value===true && !replaceAsked){replaceAsked=true;problem="“"+name+"” is already here. Choose Replace to write over it.";return}
        close();picked([path])
    }
    function sizeText(e){
        if(e.folder || e.size===null || e.size===undefined)return ""
        if(e.size<1024)return e.size+" B"
        const units=["KB","MB","GB","TB"];let value=e.size/1024,unit=0
        while(value>=1024 && unit<units.length-1){value/=1024;unit++}
        return value.toLocaleString(Qt.locale(),"f",value<10?1:0)+" "+units[unit]
    }
    function timeText(e){return e.modified?new Date(e.modified*1000).toLocaleString(Qt.locale(),Locale.ShortFormat):""}

    contentItem:ColumnLayout {
        spacing:6
        RowLayout {
            Layout.fillWidth:true;spacing:2
            IconButton {objectName:"PickerUp";symbol:"parent";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:!!picker.listing.parent;ToolTip.visible:hovered;ToolTip.text:"Up one folder (Backspace)";onClicked:picker.up()}
            IconButton {symbol:"home";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"Home folder";onClicked:picker.go("")}
            IconButton {symbol:"refresh";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"Refresh";onClicked:picker.go(picker.folder)}
            UiTextField {id:pathField;objectName:"PickerPath";Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;selectByMouse:true;placeholderText:"Folder on this computer";onAccepted:picker.go(text.trim())}
        }
        RowLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;spacing:6
            Rectangle {
                Layout.preferredWidth:150;Layout.fillHeight:true;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");radius:2
                ListView {
                    id:placeList;objectName:"PickerPlaces";anchors.fill:parent;anchors.margins:3;clip:true;model:picker.places
                    delegate:ItemDelegate {
                        id:place;required property var modelData;Accessible.name:AppStyle.Typography.textsIn(contentItem);width:placeList.width;height:AppStyle.Density.rowHeight+2;padding:0;leftPadding:6
                        readonly property bool here:picker.folder.toLowerCase().replace(/[\\\/]+$/,"")===modelData.path.toLowerCase().replace(/[\\\/]+$/,"")
                        background:Rectangle {color:place.here?AppStyle.Theme.color("#354756"):place.hovered?AppStyle.Theme.color("#252a2e"):"transparent";radius:2}
                        contentItem:Row {
                            spacing:6
                            Image {anchors.verticalCenter:parent.verticalCenter;width:16;height:16;sourceSize:Qt.size(32,32);source:AppStyle.Theme.icon((place.modelData.name==="Home"?"home":/:$/.test(place.modelData.name) || place.modelData.path==="/"?"drive":"folder"))}
                            PlainLabel {anchors.verticalCenter:parent.verticalCenter;text:place.modelData.name;font.pixelSize:AppStyle.Typography.px(11);elide:Text.ElideRight;width:placeList.width-34}
                        }
                        onClicked:picker.go(modelData.path)
                    }
                }
            }
            Rectangle {
                Layout.fillWidth:true;Layout.fillHeight:true;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");radius:2
                ColumnLayout {
                    anchors.fill:parent;anchors.margins:1;spacing:0
                    Rectangle {
                        Layout.fillWidth:true;implicitHeight:AppStyle.Density.rowHeight;color:AppStyle.Theme.color("#303030")
                        RowLayout {
                            anchors.fill:parent;anchors.leftMargin:30;anchors.rightMargin:8;spacing:8
                            PlainLabel {Layout.fillWidth:true;text:"Name";font.pixelSize:AppStyle.Typography.px(11)}
                            PlainLabel {Layout.preferredWidth:80;horizontalAlignment:Text.AlignRight;text:"Size";font.pixelSize:AppStyle.Typography.px(11)}
                            PlainLabel {Layout.preferredWidth:140;text:"Modified";font.pixelSize:AppStyle.Typography.px(11)}
                        }
                    }
                    ListView {
                        id:list;objectName:"PickerList";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:picker.shown;activeFocusOnTab:true
                        ScrollBar.vertical:ScrollBar {}
                        Keys.onPressed:function(event){
                            const rows=picker.shown
                            if(event.key===Qt.Key_Backspace)picker.up()
                            else if(event.key===Qt.Key_Return || event.key===Qt.Key_Enter){if(picker.selection.length===1 && (picker.entry(picker.selection[0]) || {}).folder)picker.activate(picker.selection[0]);else if(picker.ready)picker.accept_()}
                            else if((event.key===Qt.Key_Down || event.key===Qt.Key_Up) && rows.length){
                                const at=rows.findIndex(e=>e.name===picker.selection[picker.selection.length-1])
                                const next=Math.max(0,Math.min(rows.length-1,at+(event.key===Qt.Key_Down?1:-1)))
                                picker.click(rows[next].name,event.modifiers & Qt.ShiftModifier);list.positionViewAtIndex(next,ListView.Contain)
                            }
                            else if(event.key===Qt.Key_A && (event.modifiers & Qt.ControlModifier) && picker.mode==="files")picker.selection=rows.map(e=>e.name)
                            else return
                            event.accepted=true
                        }
                        delegate:ItemDelegate {
                            id:row;required property var modelData;width:list.width;Accessible.name:AppStyle.Typography.textsIn(contentItem);height:AppStyle.Density.rowHeight;padding:0
                            readonly property bool chosen:picker.selection.includes(modelData.name)
                            readonly property bool usable:picker.selectable(modelData) || modelData.folder
                            opacity:usable?(modelData.hidden?0.7:1):0.4
                            background:Rectangle {color:row.chosen?AppStyle.Theme.color("#354756"):row.hovered?AppStyle.Theme.color("#252a2e"):"transparent";border.width:row.chosen?1:0;border.color:AppStyle.Theme.color("#6387a0")}
                            contentItem:RowLayout {
                                spacing:8
                                FileIcon {Layout.leftMargin:7;Layout.preferredWidth:16;Layout.preferredHeight:16;manager:picker.manager;name:row.modelData.name;kind:row.modelData.folder?"directory":"file"}
                                PlainLabel {Layout.fillWidth:true;text:row.modelData.name;font.pixelSize:AppStyle.Typography.px(11);elide:Text.ElideMiddle}
                                PlainLabel {Layout.preferredWidth:80;horizontalAlignment:Text.AlignRight;text:picker.sizeText(row.modelData);font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
                                PlainLabel {Layout.preferredWidth:140;Layout.rightMargin:8;text:picker.timeText(row.modelData);font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa");elide:Text.ElideRight}
                            }
                            MouseArea {
                                anchors.fill:parent
                                onClicked:function(mouse){list.forceActiveFocus();picker.click(row.modelData.name,mouse.modifiers)}
                                onDoubleClicked:picker.activate(row.modelData.name)
                            }
                        }
                        PlainLabel {anchors.centerIn:parent;visible:!picker.shown.length && !picker.problem.length;text:"This folder is empty.";color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(11)}
                    }
                }
            }
        }
        RowLayout {
            visible:picker.mode==="save" || picker.nameFilters.length>1;Layout.fillWidth:true
            PlainLabel {text:"File name";visible:picker.mode==="save"}
            UiTextField {id:nameField;objectName:"PickerName";visible:picker.mode==="save";Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;selectByMouse:true;onTextEdited:picker.replaceAsked=false;onAccepted:picker.accept_()}
            Item {visible:picker.mode!=="save";Layout.fillWidth:true}
            UiComboBox {objectName:"PickerFilter";visible:picker.nameFilters.length>1;Layout.preferredWidth:260;implicitHeight:AppStyle.Density.height
                model:picker.nameFilters;currentIndex:picker.filterIndex;onActivated:function(i){picker.filterIndex=i;picker.selection=[]}}
        }
        RowLayout {
            Layout.fillWidth:true
            UiCheckBox {text:"Show hidden items";checked:picker.showHidden;onToggled:picker.showHidden=checked;font.pixelSize:AppStyle.Typography.px(11)}
            PlainLabel {Layout.fillWidth:true;horizontalAlignment:Text.AlignRight;elide:Text.ElideLeft;font.pixelSize:AppStyle.Typography.px(11);color:picker.problem.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")
                text:picker.problem.length?picker.problem:picker.mode==="open"?(picker.selection.length?"“"+picker.selection[0]+"”":"Choose a file."):picker.mode==="files"?(picker.selection.length?picker.selection.length+" selected":"Ctrl and Shift choose several. Folders go with everything in them."):picker.mode==="folder"?(picker.selection.length===1?"Into “"+picker.selection[0]+"”":"Into this folder"):""}
        }
        RowLayout {
            Layout.fillWidth:true
            IconButton {objectName:"PickerSystem";text:"System dialog…";onClicked:{picker.systemRequested();picker.close()}}
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:picker.close()}
            IconButton {objectName:"PickerAccept";symbol:"accept";text:picker.replaceAsked?"Replace":picker.acceptText;enabled:picker.ready;onClicked:picker.accept_()}
        }
    }
}
