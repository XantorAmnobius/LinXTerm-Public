import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Logins and key files that sessions share. Passwords are not kept here.
UiDialog {
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    id:dialog
    objectName:"IdentitiesDialog"
    modal:true;title:"Saved identities";standardButtons:Dialog.Close
    required property var host
    property var identities:[]
    property string editing:""
    property string message:""
    function refresh(){const r=host.action("identities_list",{});if(r.ok)identities=r.value.identities}
    function clearForm(){editing="";nameField.clear();loginField.clear();keyField.clear()}
    function edit(item){editing=item.id;nameField.text=item.name;loginField.text=item.username;keyField.text=item.identity_file||"";message=""}
    function save(){
        const r=host.action("identities_save",{id:editing,name:nameField.text,username:loginField.text,identity_file:keyField.text})
        message=r.ok?"Saved. Sessions that follow this identity were updated.":r.error
        if(r.ok){identities=r.value.identities;clearForm()}
        return r.ok
    }
    function remove(id){const r=host.action("identities_remove",{id:id});message=r.ok?"Removed. Sessions that followed it keep their login and key.":r.error;if(r.ok){identities=r.value.identities;if(editing===id)clearForm()}return r.ok}
    onOpened:{message="";clearForm();refresh()}
    UiFileDialog {id:keyChooser;title:"Choose a private key";onAccepted:keyField.text=dialog.host.manager.local_file_path(selectedFile.toString())}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        PlainLabel {text:"Sessions can follow one of these for their login and private key. Change it here and they all change. Choose one on a session's Network page.";wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)}
        ListView {id:list;objectName:"IdentityList";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:90;clip:true;model:dialog.identities
            delegate:RowLayout {required property var modelData;width:ListView.view.width;height:Math.max(34,AppStyle.Density.rowHeight)
                PlainLabel {text:modelData.name;elide:Text.ElideRight;Layout.fillWidth:true}
                PlainLabel {text:modelData.username+(modelData.identity_file?" · key":"");color:AppStyle.Theme.color("#aaaaaa");elide:Text.ElideRight;Layout.preferredWidth:180}
                IconButton {symbol:"edit";text:"Edit";onClicked:dialog.edit(modelData)}
                IconButton {symbol:"delete";text:"Remove";onClicked:dialog.remove(modelData.id)}
            }
        }
        GridLayout {columns:3;Layout.fillWidth:true;rowSpacing:AppStyle.Density.gap
            PlainLabel {text:"Name"} UiTextField {id:nameField;objectName:"IdentityName";maximumLength:120;selectByMouse:true;Layout.fillWidth:true;Layout.columnSpan:2}
            PlainLabel {text:"Login"} UiTextField {id:loginField;objectName:"IdentityLogin";maximumLength:256;selectByMouse:true;Layout.fillWidth:true;Layout.columnSpan:2}
            PlainLabel {text:"Private key"} UiTextField {id:keyField;objectName:"IdentityKey";selectByMouse:true;placeholderText:"Optional";Layout.fillWidth:true}
            IconButton {symbol:"folder";text:"Browse…";onClicked:keyChooser.open()}
        }
        RowLayout {
            IconButton {objectName:"IdentitySave";symbol:"accept";text:dialog.editing.length?"Save changes":"Add";enabled:nameField.text.trim().length>0;onClicked:dialog.save()}
            IconButton {visible:dialog.editing.length>0;symbol:"cancel";text:"Cancel";onClicked:dialog.clearForm()}
        }
        PlainLabel {visible:dialog.message.length>0;text:dialog.message;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa")}
    }
}
