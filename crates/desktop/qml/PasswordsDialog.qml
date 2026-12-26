import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Saved passwords. Seeing or moving them takes the master password; the window's controls are the
// only way in, since agents have no route to these actions.
UiDialog {
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    component HelpText: PlainLabel { wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    id:dialog
    objectName:"PasswordsDialog"
    modal:true;title:"Saved passwords";standardButtons:Dialog.Close
    required property var host
    property var status:({master_set:false,unlocked:false,busy:false,minimum_master:8,minimum_file:12})
    property var entries:[]
    property var revealed:({})
    property string message:""
    property bool failed:false
    property var pendingDone:null
    property string mode:""
    property var preview:[]
    property string filePath:""
    readonly property bool unlocked:status.unlocked===true
    // The filter matches what each row shows: the session's name, its user and its host or address.
    property string filterText:""
    readonly property var shownEntries:{const words=filterText.trim().toLowerCase();return words.length?entries.filter(e=>String(e.name).toLowerCase().includes(words)):entries}
    readonly property var shownSaved:shownEntries.filter(e=>e.saved)
    readonly property bool allShown:shownSaved.length>0 && shownSaved.every(e=>revealed[e.key]!==undefined)

    function call(name,payload){return host.action(name,payload || {})}
    function refresh(){const r=call("vault_status");if(r.ok)status=r.value;return r}
    function report(ok,text){failed=!ok;message=text}
    function begin(name,payload,done,quiet){
        const r=call(name,payload)
        if(!r.ok){report(false,r.error);return false}
        pendingDone=done||null
        if(!quiet){message="Working…";failed=false}
        refresh();poll.start();return true
    }
    function finished(result){const done=pendingDone;pendingDone=null;refresh();if(done)done(result)}
    function clearFields(){masterField.clear();masterConfirm.clear();currentField.clear();filePassword.clear();filePasswordConfirm.clear()}
    function lock(){call("vault_lock");revealed={};filterText="";entries=[];preview=[];mode="";clearFields();refresh()}
    function loadEntries(){begin("vault_list",{},result=>{entries=result.entries},true)}
    function afterUnlock(){clearFields();mode="";message="";loadEntries()}
    function submitMaster(){
        if(status.master_set)return begin("vault_unlock",{password:masterField.text},afterUnlock)
        if(masterField.text!==masterConfirm.text){report(false,"The two passwords do not match.");return false}
        return begin("vault_set",{password:masterField.text},afterUnlock)
    }
    function submitChange(){
        if(masterField.text!==masterConfirm.text){report(false,"The two new passwords do not match.");return false}
        return begin("vault_change",{current:currentField.text,password:masterField.text},()=>{clearFields();mode="";report(true,"Master password changed.")})
    }
    function submitRemove(){return begin("vault_remove",{password:currentField.text},()=>{lock();report(true,"Master password removed. Saved passwords stay in the system vault and can no longer be viewed here.")})}
    function resetForgotten(){return begin("vault_reset",{confirm:true},()=>{lock();report(true,"Master password and listed saved passwords were removed.")})}
    function reveal(key){begin("vault_reveal",{key:key},result=>{const copy=Object.assign({},revealed);copy[result.key]=result.secret;revealed=copy;report(true,"");hide.restart()})}
    function conceal(key){const copy=Object.assign({},revealed);delete copy[key];revealed=copy}
    // Every saved password the filter shows, one after another from the unlocked vault: the master
    // password is not asked again. They hide together, as one shown alone does.
    function revealAll(){
        const keys=shownSaved.filter(e=>revealed[e.key]===undefined).map(e=>e.key)
        const next=()=>{
            if(!keys.length){report(true,"Showing "+shownSaved.length+(shownSaved.length===1?" password":" passwords")+". They hide again after 30 seconds.");hide.restart();return}
            const key=keys.shift()
            begin("vault_reveal",{key:key},result=>{const copy=Object.assign({},revealed);copy[result.key]=result.secret;revealed=copy;next()},true)
        }
        next()
    }
    function hideAll(){revealed={};message=""}
    function exportTo(path){
        if(filePassword.text!==filePasswordConfirm.text){report(false,"The two file passwords do not match.");return false}
        return begin("vault_export",{path:path,file_password:filePassword.text},result=>{clearFields();mode="";report(true,"Exported "+result.exported+" passwords. Keep the file and its password apart.")})
    }
    function previewFile(path){filePath=path;return begin("vault_import_preview",{path:path,file_password:filePassword.text},result=>{preview=result.preview.map(e=>Object.assign({},e,{chosen:true}));report(true,"")})}
    function commitImport(){
        const keys=preview.filter(e=>e.chosen).map(e=>e.key)
        return begin("vault_import_commit",{keys:keys,replace:replaceExisting.checked},result=>{clearFields();preview=[];mode="";report(true,"Imported "+result.imported+" passwords; kept "+result.kept+" already saved here.");loadEntries()})
    }
    onOpened:{message="";failed=false;mode="";refresh();if(unlocked)loadEntries()}
    onClosed:lock()
    Timer {id:poll;interval:60;repeat:true
        onTriggered:{
            const r=dialog.call("vault_poll")
            if(!r.ok){stop();dialog.pendingDone=null;dialog.report(false,r.error);dialog.refresh();return}
            if(r.value.busy)return
            stop();if(r.value.result!==undefined)dialog.finished(r.value.result)
        }
    }
    Timer {id:hide;interval:30000;onTriggered:dialog.revealed={}}
    UiFileDialog {id:exportChooser;title:"Export saved passwords";fileMode:NativeDialogs.FileDialog.SaveFile;nameFilters:["LinXTerm credentials (*.lxcred)"];defaultSuffix:"lxcred";onAccepted:dialog.exportTo(dialog.host.manager.local_file_path(selectedFile.toString()))}
    UiFileDialog {id:importChooser;title:"Import saved passwords";fileMode:NativeDialogs.FileDialog.OpenFile;nameFilters:["LinXTerm credentials (*.lxcred)","All files (*)"];onAccepted:dialog.previewFile(dialog.host.manager.local_file_path(selectedFile.toString()))}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        HelpText {visible:!dialog.unlocked && !dialog.status.master_set;text:"Set a master password to view saved passwords or move them to another computer. It controls LinXTerm's access to them. They stay in your system's own vault, and other programs running as you can still reach that vault."}
        HelpText {visible:!dialog.unlocked && dialog.status.master_set;text:"Enter the master password to view or move saved passwords. It locks again after five minutes without use and when this window closes."}
        GridLayout {visible:!dialog.unlocked;columns:2;Layout.fillWidth:true;rowSpacing:AppStyle.Density.gap
            PlainLabel {text:"Master password"}
            UiTextField {id:masterField;objectName:"MasterPassword";echoMode:TextInput.Password;Layout.fillWidth:true;onAccepted:dialog.submitMaster()}
            PlainLabel {visible:!dialog.status.master_set;text:"Type it again"}
            UiTextField {id:masterConfirm;objectName:"MasterConfirm";visible:!dialog.status.master_set;echoMode:TextInput.Password;Layout.fillWidth:true;onAccepted:dialog.submitMaster()}
        }
        RowLayout {visible:!dialog.unlocked
            IconButton {objectName:"MasterSubmit";symbol:"key";text:dialog.status.master_set?"Unlock":"Set master password";enabled:!dialog.status.busy && masterField.text.length>0;onClicked:dialog.submitMaster()}
            IconButton {visible:dialog.status.master_set;symbol:"delete";text:"Forgot it…";onClicked:forgotDialog.open()}
        }
        GridLayout {visible:dialog.unlocked && (dialog.mode==="change" || dialog.mode==="remove");columns:2;Layout.fillWidth:true;rowSpacing:AppStyle.Density.gap
            PlainLabel {text:"Current master password"}
            UiTextField {id:currentField;echoMode:TextInput.Password;Layout.fillWidth:true}
            PlainLabel {visible:dialog.mode==="change";text:"New master password"}
            UiTextField {id:newMaster;visible:dialog.mode==="change";echoMode:TextInput.Password;Layout.fillWidth:true;onTextChanged:masterField.text=text}
            PlainLabel {visible:dialog.mode==="change";text:"Type it again"}
            UiTextField {visible:dialog.mode==="change";echoMode:TextInput.Password;Layout.fillWidth:true;onTextChanged:masterConfirm.text=text}
        }
        RowLayout {visible:dialog.unlocked && (dialog.mode==="change" || dialog.mode==="remove")
            IconButton {symbol:"accept";text:dialog.mode==="change"?"Change":"Remove master password";enabled:!dialog.status.busy;onClicked:dialog.mode==="change"?dialog.submitChange():dialog.submitRemove()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:{dialog.mode="";dialog.clearFields()}}
        }
        GridLayout {visible:dialog.unlocked && (dialog.mode==="export" || dialog.mode==="import");columns:2;Layout.fillWidth:true;rowSpacing:AppStyle.Density.gap
            PlainLabel {text:"File password"}
            UiTextField {id:filePassword;objectName:"FilePassword";echoMode:TextInput.Password;Layout.fillWidth:true;placeholderText:"At least "+dialog.status.minimum_file+" characters"}
            PlainLabel {visible:dialog.mode==="export";text:"Type it again"}
            UiTextField {id:filePasswordConfirm;objectName:"FilePasswordConfirm";visible:dialog.mode==="export";echoMode:TextInput.Password;Layout.fillWidth:true}
        }
        HelpText {visible:dialog.unlocked && dialog.mode==="export";text:"The file is encrypted with this password, which nothing can recover. Only accounts in your session list that have a saved password are included."}
        UiCheckBox {id:replaceExisting;objectName:"ImportReplace";visible:dialog.unlocked && dialog.mode==="import" && dialog.preview.length>0;text:"Replace passwords already saved here"}
        ListView {visible:dialog.unlocked && dialog.mode==="import" && dialog.preview.length>0;Layout.fillWidth:true;Layout.preferredHeight:120;clip:true;model:dialog.preview
            delegate:UiCheckBox {required property var modelData;required property int index;width:ListView.view.width;text:modelData.name+(modelData.exists?" · already saved here":"");checked:modelData.chosen;onToggled:dialog.preview[index].chosen=checked}
        }
        RowLayout {visible:dialog.unlocked && (dialog.mode==="export" || dialog.mode==="import")
            IconButton {visible:dialog.mode==="export";symbol:"export";text:"Choose file and export";enabled:!dialog.status.busy && filePassword.text.length>0;onClicked:exportChooser.open()}
            IconButton {visible:dialog.mode==="import" && !dialog.preview.length;symbol:"import";text:"Choose file and read it";enabled:!dialog.status.busy && filePassword.text.length>0;onClicked:importChooser.open()}
            IconButton {visible:dialog.mode==="import" && dialog.preview.length>0;symbol:"accept";text:"Import selected";enabled:!dialog.status.busy;onClicked:dialog.commitImport()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:{dialog.mode="";dialog.preview=[];dialog.clearFields()}}
        }
        UiTextField {id:passwordFilter;objectName:"PasswordFilter";visible:dialog.unlocked && dialog.mode==="";Layout.fillWidth:true;selectByMouse:true;placeholderText:"Filter by name, address or user";text:dialog.filterText;onTextChanged:dialog.filterText=text}
        PlainLabel {visible:dialog.unlocked && dialog.mode==="" && dialog.entries.length>0 && !dialog.shownEntries.length;text:"No saved account matches “"+dialog.filterText.trim()+"”.";color:AppStyle.Theme.color("#aaaaaa")}
        ListView {id:accountList;objectName:"PasswordList";visible:dialog.unlocked && dialog.mode==="";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:90;clip:true;model:dialog.shownEntries
            delegate:RowLayout {required property var modelData;width:ListView.view.width;height:Math.max(34,AppStyle.Density.rowHeight)
                PlainLabel {text:modelData.name;elide:Text.ElideRight;Layout.fillWidth:true;Layout.minimumWidth:80;Layout.preferredWidth:140}
                UiTextField {visible:modelData.saved;Layout.fillWidth:true;Layout.minimumWidth:80;Layout.preferredWidth:120;readOnly:true;selectByMouse:true;echoMode:dialog.revealed[modelData.key]!==undefined?TextInput.Normal:TextInput.Password;text:dialog.revealed[modelData.key]!==undefined?dialog.revealed[modelData.key]:"••••••••"}
                PlainLabel {visible:!modelData.saved;text:"No saved password";color:AppStyle.Theme.color("#aaaaaa");Layout.fillWidth:true;Layout.preferredWidth:120}
                IconButton {visible:modelData.saved;symbol:"find";text:dialog.revealed[modelData.key]!==undefined?"Hide":"Show";onClicked:dialog.revealed[modelData.key]!==undefined?dialog.conceal(modelData.key):dialog.reveal(modelData.key)}
                IconButton {visible:modelData.saved && dialog.revealed[modelData.key]!==undefined;symbol:"copy";text:"Copy";onClicked:{dialog.host.copyText(dialog.revealed[modelData.key]);dialog.report(true,"Copied. The clipboard keeps it until something else is copied.")}}
                IconButton {visible:modelData.saved;symbol:"delete";text:"Forget";onClicked:{dialog.host.sshCall("forget",{key:modelData.key});forgetRefresh.restart()}}
            }
        }
        Timer {id:forgetRefresh;interval:400;onTriggered:if(dialog.unlocked)dialog.loadEntries()}
        Flow {visible:dialog.unlocked && dialog.mode==="";spacing:AppStyle.Density.gap;Layout.fillWidth:true
            IconButton {objectName:"PasswordsShowAll";symbol:"find";text:dialog.allShown?"Hide all":"Show all";enabled:dialog.shownSaved.length>0 && !dialog.status.busy;onClicked:dialog.allShown?dialog.hideAll():dialog.revealAll()}
            IconButton {objectName:"PasswordsExport";symbol:"export";text:"Export…";onClicked:{dialog.mode="export";dialog.message=""}}
            IconButton {objectName:"PasswordsImport";symbol:"import";text:"Import…";onClicked:{dialog.mode="import";dialog.preview=[];dialog.message=""}}
            IconButton {symbol:"key";text:"Change master…";onClicked:{dialog.mode="change";dialog.message=""}}
            IconButton {symbol:"delete";text:"Remove master…";onClicked:{dialog.mode="remove";dialog.message=""}}
            IconButton {objectName:"PasswordsLock";symbol:"cancel";text:"Lock";onClicked:dialog.lock()}
        }
        PlainLabel {visible:dialog.message.length>0;text:dialog.message;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:dialog.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")}
        Item {visible:!dialog.unlocked;Layout.fillHeight:true}
    }
    UiDialog {id:forgotDialog;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);height:190;title:"Forgot the master password?";standardButtons:Dialog.Yes|Dialog.No
        contentItem:UiLabel {text:"A master password cannot be recovered. This removes it and every saved password listed for your sessions, so you sign in again next time. Continue?";textFormat:Text.PlainText;wrapMode:Text.WordWrap}
        onAccepted:dialog.resetForgotten()
    }
}
