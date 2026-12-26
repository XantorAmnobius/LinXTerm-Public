import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Joining another person's shared tab, with the invitation they gave. The tab
// opens at once and says when the other person has let you in.
UiDialog {
    id:dialog
    objectName:"JoinTabDialog"
    property var manager
    property string error:""
    signal joined(string id)
    component HelpText: UiLabel { textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    modal:true;title:"Join a shared tab";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function join(){
        const r=call("share_join",{invitation:invitationField.text.trim(),name:nameField.text.trim()})
        if(!r.ok){error=r.error;return r}
        error="";invitationField.text="";close();joined(r.value.id);return r
    }
    onOpened:{error="";invitationField.forceActiveFocus()}
    contentItem: ColumnLayout { spacing:10
        HelpText { Layout.fillWidth:true; text:"Paste the invitation the other person gave you. LinXTerm checks that the computer answering is the one that made it, and the other person decides whether you watch or type." }
        GridLayout { columns:2; Layout.fillWidth:true
            IconLabel { symbol:"key"; text:"Invitation" }
            UiTextField { id:invitationField; objectName:"JoinInvitation"; placeholderText:"linxterm-share://"; Layout.fillWidth:true; Layout.minimumWidth:420; onAccepted:dialog.join() }
            IconLabel { symbol:"user"; text:"Your name, as they see it" }
            UiTextField { id:nameField; objectName:"JoinName"; maximumLength:60; Layout.fillWidth:true }
        }
        UiLabel { objectName:"JoinError"; visible:dialog.error.length>0; text:dialog.error; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        RowLayout { Layout.alignment:Qt.AlignRight
            IconButton { objectName:"JoinStart"; symbol:"connect"; text:"Join"; enabled:invitationField.text.trim().length>0; onClicked:dialog.join() }
            IconButton { symbol:"cancel"; text:"Cancel"; onClicked:dialog.close() }
        }
    }
}
