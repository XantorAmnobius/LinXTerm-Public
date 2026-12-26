import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Shows what another client's file contains before anything is saved. Parsing is in the core.
UiDialog {
    id:dialog
    required property var workspaceRoot
    property string path:""
    property var preview:({format:"",sessions:[],skipped:[],skipped_count:0,notes:[]})
    property var chosen:[]
    property string error:""
    readonly property int selectedCount:chosen.filter(Boolean).length
    title:"Import sessions"+(preview.format.length?" from "+preview.format:"");modal:true;standardButtons:Dialog.NoButton
    readonly property var protocolNames:({ssh:"SSH",rdp:"RDP",sftp:"SFTP",ftp:"FTP",telnet:"Telnet",rlogin:"Rlogin"})
    function target(item){
        const s=item.session,t=s.settings,user=t.username||""
        if(t.protocol==="serial")return "Serial "+t.device+" · "+t.baud+" "+t.data_bits+({even:"E",odd:"O"}[t.parity]||"N")+t.stop_bits
        const security=t.protocol!=="ftp"?"":t.security==="none"?" (no encryption)":t.security==="implicit"?" (implicit TLS)":" (TLS)"
        return (protocolNames[t.protocol]||t.protocol)+" "+(user.length?user+"@":"")+s.host+":"+s.port+security
    }
    function openFor(file){
        const result=workspaceRoot.action("import_foreign_preview",{path:file})
        if(!result.ok){error=result.error;preview={format:"",sessions:[],skipped:[],skipped_count:0,notes:[]};chosen=[];path="";open();return false}
        error="";path=file;preview=result.value
        // Sessions that are already saved start unticked, so importing twice changes nothing.
        chosen=preview.sessions.map(p=>!p.duplicate)
        open();return true
    }
    function setAll(value){chosen=preview.sessions.map(()=>value)}
    function toggle(index,value){const next=chosen.slice();next[index]=value;chosen=next}
    function apply(){
        const indices=[];chosen.forEach((on,i)=>{if(on)indices.push(i)})
        const result=workspaceRoot.action("import_foreign_apply",{path:path,indices:indices,names:indices.map(i=>preview.sessions[i].session.name)})
        if(result.ok)close();else error=result.error
        return result
    }
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {
            visible:dialog.preview.format.length>0;text:"Passwords and keys are never read from this file. Nothing connects until you open a session.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")
        }
        RowLayout {
            visible:dialog.preview.sessions.length>0;Layout.fillWidth:true
            UiLabel {text:dialog.selectedCount+" of "+dialog.preview.sessions.length+" selected";textFormat:Text.PlainText;Layout.fillWidth:true}
            IconButton {text:"Select all";onClicked:dialog.setAll(true)}
            IconButton {text:"Select none";onClicked:dialog.setAll(false)}
        }
        ListView {
            id:rows;Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:80;clip:true;spacing:1;model:dialog.preview.sessions
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                id:row;required property var modelData;required property int index
                readonly property alias tick:tick
                width:rows.width;height:content.implicitHeight+6;color:AppStyle.Theme.color("#252525")
                RowLayout {
                    id:content;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:4
                    UiCheckBox {
                        id:tick;objectName:"importTick";Accessible.name:row.modelData.session.name
                        readonly property bool shouldBeChecked:dialog.chosen[row.index]===true
                        checked:shouldBeChecked
                        // A click replaces the binding, which would leave Select all unable to update this box.
                        onToggled:{dialog.toggle(row.index,checked);checked=Qt.binding(()=>shouldBeChecked)}
                    }
                    ColumnLayout {
                        Layout.fillWidth:true;spacing:0
                        UiLabel {text:row.modelData.session.name+(row.modelData.duplicate?"  (already saved)":"");textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                        UiLabel {text:dialog.target(row.modelData)+" · "+row.modelData.session.folder;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
                        UiLabel {visible:row.modelData.notes.length>0;text:"Not imported: "+row.modelData.notes.join(", ");textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#e4b16b")}
                    }
                }
            }
        }
        ScrollView {
            visible:dialog.preview.skipped_count>0 || dialog.preview.notes.length>0;Layout.fillWidth:true;Layout.preferredHeight:Math.min(110,skippedText.implicitHeight+6);clip:true;contentWidth:availableWidth
            UiLabel {
                id:skippedText;width:parent.width;textFormat:Text.PlainText;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#e4b16b")
                text:dialog.preview.notes.concat(dialog.preview.skipped_count?[dialog.preview.skipped_count+" not offered:"]:[]).concat(dialog.preview.skipped.map(s=>s.name+": "+s.reason)).join("\n")
            }
        }
        UiLabel {visible:dialog.error.length>0;text:dialog.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        RowLayout {
            Layout.alignment:Qt.AlignRight
            IconButton {symbol:"import";text:"Import "+dialog.selectedCount+(dialog.selectedCount===1?" session":" sessions");enabled:dialog.selectedCount>0;onClicked:dialog.apply()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.close()}
        }
    }
}
