import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Saved sessions that are the same connection: the same kind, address, port and
// user, with case ignored and an RDP account's domain taken with it. The person chooses which to
// remove; nothing is removed without asking.
UiDialog {
    id:dupes
    objectName:"DuplicateSessions"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(720,parent ? parent.width-40 : 720)
    height:Math.min(560,parent ? parent.height-40 : 560)
    title:"Duplicate sessions"
    standardButtons:Dialog.NoButton
    required property var controller
    property var groups:[]
    property var chosen:[]
    property string message:""
    function load(){const r=controller.action("duplicate_groups");groups=r.ok?r.value:[];chosen=chosen.filter(id=>groups.some(g=>g.sessions.some(s=>s.id===id)))}
    function show(){chosen=[];message="";load();open()}
    function toggle(id,on){chosen=on?chosen.filter(c=>c!==id).concat([id]):chosen.filter(c=>c!==id)}
    // The first of each group is kept; the others are chosen.
    function chooseCopies(){chosen=[].concat(...groups.map(g=>g.sessions.slice(1).map(s=>s.id)))}
    function removeChosen(){
        const r=controller.action("remove_sessions",{ids:chosen})
        message=r.ok?"Removed "+chosen.length+(chosen.length===1?" saved session.":" saved sessions."):r.error
        chosen=[];load();return r
    }
    contentItem:ColumnLayout {
        spacing:8
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:dupes.groups.length ? "These saved sessions connect to the same address as the same user. Choose the ones to remove; their tabs, if open, stay open." : "No two saved sessions connect to the same address as the same user."}
        ListView {
            id:list;objectName:"DuplicateGroups";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:10
            model:dupes.groups
            ScrollBar.vertical:ScrollBar {}
            delegate:ColumnLayout {
                required property var modelData
                width:list.width-14;spacing:2
                UiLabel {text:modelData.label;font.bold:true;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                Repeater {
                    model:modelData.sessions
                    delegate:UiCheckBox {
                        required property var modelData
                        objectName:"Duplicate-"+modelData.id;Layout.fillWidth:true;wrap:true
                        text:modelData.name+(modelData.folder?"  ·  "+modelData.folder:"")
                        checked:dupes.chosen.includes(modelData.id);onToggled:dupes.toggle(modelData.id,checked)
                    }
                }
            }
        }
        UiLabel {Layout.fillWidth:true;visible:dupes.message.length>0;text:dupes.message;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#8fd18f")}
        Flow {
            Layout.fillWidth:true;spacing:6
            IconButton {objectName:"DuplicateChooseCopies";symbol:"accept";text:"Choose all but the first of each";enabled:dupes.groups.length>0;onClicked:dupes.chooseCopies()}
            IconButton {objectName:"DuplicateRemove";symbol:"delete";text:"Remove "+dupes.chosen.length+" chosen…";enabled:dupes.chosen.length>0;onClicked:confirm.open()}
            IconButton {symbol:"close";text:"Close";onClicked:dupes.close()}
        }
    }
    UiDialog {
        id:confirm;objectName:"DuplicateConfirm";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;title:"Remove saved sessions?";standardButtons:Dialog.Yes | Dialog.No
        UiLabel {width:420;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:"Only the saved connection settings of the "+dupes.chosen.length+" chosen sessions are removed. Passwords kept in the system vault stay, as the sessions left use them."}
        onAccepted:dupes.removeChosen()
    }
}
