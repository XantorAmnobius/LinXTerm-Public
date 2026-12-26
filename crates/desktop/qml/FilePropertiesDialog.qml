import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Permissions, owner and group of the items chosen in a file panel: read from the
// server first, with its users and groups, and changed only after Apply. With "Apply to everything
// inside", the items inside the folders are counted first, and the count is shown before Apply.
UiDialog {
    id:dialog
    objectName:"FilePropertiesDialog"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(520,parent ? parent.width-40 : 520)
    title:paths.length===1 ? "Properties of "+safe(baseName(paths[0])) : "Properties of "+paths.length+" items"
    standardButtons:Dialog.NoButton
    signal recount(bool recursive)
    signal apply(var change)
    property var paths:[]
    property var summary:({})
    property bool reading:false
    property string problem:""
    // The values the dialog started from, to tell what a person changed.
    property int startMode:0
    property bool settingMode:false
    // The owner and group as the dialog showed them. They are applied only when Change owner or
    // Change group is ticked, which typing or choosing a name does, so changing permissions alone never
    // changes an owner. Ticked, the name goes to every item, inside the folders too, even when the
    // folder itself already has it (files copied in as root kept root otherwise).
    property string startOwner:""
    property string startGroup:""
    readonly property bool hasFolder:(summary.folders || 0)>0
    readonly property var bitNames:[["Owner",0o400,0o200,0o100],["Group",0o40,0o20,0o10],["Others",0o4,0o2,0o1]]
    function baseName(path){const i=path.lastIndexOf("/");return i>=0?path.substring(i+1):path}
    function safe(text){return String(text).replace(/[\u0000-\u001f\u007f]/g,"?")}
    function octal(mode){return (mode & 0o7777).toString(8).padStart(4,"0")}
    function show(chosen,value){
        const keepChoices=visible && JSON.stringify(chosen)===JSON.stringify(paths)
        const typedOwner=ownerBox.editText,typedGroup=groupBox.editText
        paths=chosen;summary=value;problem=""
        if(!keepChoices){
            startMode=(value.mode===null || value.mode===undefined)?0o644:value.mode
            setMode(startMode)
            changeMode.checked=!value.mixed_mode
            startOwner=value.mixed_owner ? "" : (value.owner || (value.uid!==null && value.uid!==undefined ? String(value.uid) : ""))
            startGroup=value.mixed_group ? "" : (value.group || (value.gid!==null && value.gid!==undefined ? String(value.gid) : ""))
            restoreNames(startOwner,startGroup)
            changeOwner.checked=false;changeGroup.checked=false
            filesTake.checked=true;foldersTake.checked=true
        }else{
            // A new list of users and groups resets an editable box to its first name: keep what was there.
            restoreNames(typedOwner,typedGroup)
        }
        // The box always says what the count above it covers.
        recursive.checked=!!value.recursive
        if(!visible)open()
    }
    property bool settingNames:false
    function restoreNames(owner,group){
        settingNames=true;ownerBox.editText=owner;groupBox.editText=group;settingNames=false
        Qt.callLater(()=>{settingNames=true;ownerBox.editText=owner;groupBox.editText=group;settingNames=false})
    }
    function currentMode(){
        let mode=0
        for(let i=0;i<bits.count;i++){const box=bits.itemAt(i);if(box && box.checked)mode|=box.bit}
        if(setUid.checked)mode|=0o4000;if(setGid.checked)mode|=0o2000;if(sticky.checked)mode|=0o1000
        return mode
    }
    function setMode(mode){
        settingMode=true
        for(let i=0;i<bits.count;i++){const box=bits.itemAt(i);if(box)box.checked=(mode & box.bit)!==0}
        setUid.checked=(mode & 0o4000)!==0;setGid.checked=(mode & 0o2000)!==0;sticky.checked=(mode & 0o1000)!==0
        if(!octalField.activeFocus)octalField.text=octal(mode)
        settingMode=false
    }
    function modeChanged(){if(!settingMode && !octalField.activeFocus)octalField.text=octal(currentMode())}
    // A name from the server's list, or a number.
    function idOf(text,accounts,what){
        const wanted=text.trim()
        if(!wanted.length)return {error:"Enter the "+what+"'s name or number."}
        const found=(accounts || []).find(a=>a.name===wanted)
        if(found)return {id:found.id}
        if(/^[0-9]{1,10}$/.test(wanted) && Number(wanted)<=4294967295)return {id:Number(wanted)}
        return {error:"The server has no "+what+" named "+safe(wanted)+"."}
    }
    function applyClicked(){
        problem=""
        const change={confirm:summary.confirm,files:recursive.checked && filesTake.checked,folders:recursive.checked && foldersTake.checked}
        if(changeMode.checked)change.mode=currentMode()
        // Items that have the owner or group already are left as they are by the server's side.
        if(changeOwner.checked){
            const owner=idOf(ownerBox.editText,summary.users,"owner")
            if(owner.error){problem=owner.error;return}
            change.owner=owner.id
        }
        if(changeGroup.checked){
            const group=idOf(groupBox.editText,summary.groups,"group")
            if(group.error){problem=group.error;return}
            change.group=group.id
        }
        if(change.mode===undefined && change.owner===undefined && change.group===undefined){problem="Nothing was changed.";return}
        apply(change)
    }
    function countText(){
        if(reading)return "Reading the items…"
        const s=summary,parts=[]
        if(s.files)parts.push(s.files+(s.files===1?" file":" files"))
        if(s.folders)parts.push(s.folders+(s.folders===1?" folder":" folders"))
        if(s.other)parts.push(s.other+" other")
        let text=(s.recursive?"With everything inside: ":"")+(parts.join(", ") || "Nothing")+"."
        if(s.links)text+=" "+s.links+(s.links===1?" link is":" links are")+" left as "+(s.links===1?"it is":"they are")+"."
        return text
    }
    // What inside the folders differs from the folder: what ticking a change would reach.
    function insideText(){
        const s=summary,parts=[]
        if(!s.recursive || reading)return ""
        if(s.modes_inside)parts.push(s.modes_inside+" other permissions")
        if(s.owners_inside)parts.push(s.owners_inside+" another owner")
        if(s.groups_inside)parts.push(s.groups_inside+" another group")
        return parts.length?"Inside: "+parts.join(", ")+". Tick what to change to give them the values above.":""
    }
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {objectName:"FilePropertiesCount";text:dialog.countText();textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
        UiCheckBox {id:changeMode;objectName:"FilePropertiesChangeMode";text:dialog.summary.mixed_mode ? "Change permissions (the items differ now)" : "Change permissions"}
        GridLayout {
            columns:4;columnSpacing:14;rowSpacing:2;enabled:changeMode.checked;opacity:enabled?1:0.5
            UiLabel {text:""} UiLabel {text:"Read"} UiLabel {text:"Write"} UiLabel {text:"Run / open"}
            Repeater {
                id:bits
                model:9
                delegate:UiCheckBox {
                    required property int index
                    readonly property int bit:dialog.bitNames[Math.floor(index/3)][1+index%3]
                    objectName:"FilePropertiesBit"+bit.toString(8)
                    Layout.row:1+Math.floor(index/3);Layout.column:1+index%3
                    Accessible.name:dialog.bitNames[Math.floor(index/3)][0]+" "+["read","write","run or open"][index%3]
                    onCheckedChanged:dialog.modeChanged()
                }
            }
            UiLabel {text:"Owner";Layout.row:1;Layout.column:0}
            UiLabel {text:"Group";Layout.row:2;Layout.column:0}
            UiLabel {text:"Others";Layout.row:3;Layout.column:0}
        }
        RowLayout {
            enabled:changeMode.checked;opacity:enabled?1:0.5;spacing:12
            UiCheckBox {id:setUid;text:"Set user ID";onCheckedChanged:dialog.modeChanged()}
            UiCheckBox {id:setGid;text:"Set group ID";onCheckedChanged:dialog.modeChanged()}
            UiCheckBox {id:sticky;text:"Sticky";onCheckedChanged:dialog.modeChanged()}
        }
        RowLayout {
            enabled:changeMode.checked;opacity:enabled?1:0.5
            UiLabel {text:"As a number"}
            UiTextField {id:octalField;objectName:"FilePropertiesOctal";Layout.preferredWidth:80;maximumLength:4;validator:RegularExpressionValidator {regularExpression:/[0-7]{0,4}/}
                onTextEdited:if(text.length>=3)dialog.setMode(parseInt(text,8))
                onEditingFinished:text=dialog.octal(dialog.currentMode())}
        }
        GridLayout {
            columns:2;columnSpacing:10;Layout.fillWidth:true
            UiCheckBox {id:changeOwner;objectName:"FilePropertiesChangeOwner";text:"Change owner"}
            UiComboBox {id:ownerBox;objectName:"FilePropertiesOwner";editable:true;Layout.fillWidth:true;model:(dialog.summary.users || []).map(a=>a.name)
                onActivated:changeOwner.checked=true}
            UiCheckBox {id:changeGroup;objectName:"FilePropertiesChangeGroup";text:"Change group"}
            UiComboBox {id:groupBox;objectName:"FilePropertiesGroup";editable:true;Layout.fillWidth:true;model:(dialog.summary.groups || []).map(a=>a.name)
                onActivated:changeGroup.checked=true}
        }
        // Typing a name ticks its change, as choosing one does; setting them from the server does not.
        Connections {target:ownerBox.contentItem;ignoreUnknownSignals:true;function onTextEdited(){if(!dialog.settingNames)changeOwner.checked=true}}
        Connections {target:groupBox.contentItem;ignoreUnknownSignals:true;function onTextEdited(){if(!dialog.settingNames)changeGroup.checked=true}}
        UiLabel {visible:!(dialog.summary.users || []).length;text:"The server's list of users and groups could not be read: enter their numbers.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.muted;font.pixelSize:AppStyle.Typography.px(11)}
        UiCheckBox {id:recursive;objectName:"FilePropertiesRecursive";visible:dialog.hasFolder || !!dialog.summary.recursive;text:"Apply to everything inside the folders"
            onToggled:dialog.recount(checked)}
        UiLabel {objectName:"FilePropertiesInside";text:dialog.insideText();visible:text.length>0;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.muted;font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {
            visible:recursive.visible && recursive.checked;enabled:changeMode.checked;Layout.leftMargin:24;spacing:12
            UiLabel {text:"Permissions inside go to"}
            UiCheckBox {id:filesTake;objectName:"FilePropertiesFiles";text:"files"}
            UiCheckBox {id:foldersTake;objectName:"FilePropertiesFolders";text:"folders"}
        }
        UiLabel {text:dialog.problem;visible:text.length>0;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        RowLayout {Layout.alignment:Qt.AlignHCenter
            IconButton {id:applyButton;objectName:"FilePropertiesApply";symbol:"accept";text:"Apply";enabled:!dialog.reading && !!dialog.summary.confirm;onClicked:dialog.applyClicked()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.close()}
        }
    }
}
