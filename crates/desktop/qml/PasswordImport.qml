import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// MobaXterm's exported passwords added to the system vault: what would be added
// and what is already saved (and stays as it is) is shown first, by account and address only.
// Passwords never reach this window.
UiDialog {
    id:passwords
    objectName:"PasswordImport"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(720,parent ? parent.width-40 : 720)
    height:Math.min(600,parent ? parent.height-40 : 600)
    title:"Import MobaXterm passwords"
    standardButtons:Dialog.NoButton
    required property var controller
    property string path:""
    property var seen:null
    property var done:null
    property string problem:""
    function openFor(file){path=file;done=null;problem="";const r=controller.action("mobaxterm_passwords",{path:file});seen=r.ok?r.value:null;if(!r.ok)problem=r.error;open();return r}
    function run(){const r=controller.action("mobaxterm_passwords",{path:path,run:true});if(r.ok)done=r.value;else problem=r.error;return r}
    function others(o){return Object.keys(o || {}).map(k=>k+" ("+o[k]+")").join(", ")}
    readonly property var shown:done || seen || ({added:[],kept:[],repeated:0,others:{},unreadable:0,failed:[]})
    contentItem:ColumnLayout {
        spacing:6
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:passwords.done ? "Added "+passwords.done.added.length+(passwords.done.added.length===1?" password":" passwords")+" to the system vault. "+passwords.done.kept.length+" already saved stayed as they were."
                : "From MobaXterm's exported passwords: SSH and SFTP lines become SSH passwords, rdp: lines RDP passwords, under the account and address they name and under saved sessions that sign in there on another port. A password already saved stays as it is: this only adds."}
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11)
            text:[passwords.shown.repeated?passwords.shown.repeated+" named twice in the file (the first is used)":"",
                  passwords.others(passwords.shown.others)?"left out, as LinXTerm keeps no password for them: "+passwords.others(passwords.shown.others):"",
                  passwords.shown.unreadable?passwords.shown.unreadable+" lines that are not account@address = password":""].filter(t=>t).join(" · ")
            visible:text.length>0}
        UiLabel {text:(passwords.done?"Added":"To add")+" ("+passwords.shown.added.length+")";font.bold:true}
        ListView {
            objectName:"PasswordImportAdded";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:80;clip:true
            model:passwords.shown.added
            ScrollBar.vertical:ScrollBar {}
            delegate:UiLabel {required property var modelData;width:ListView.view.width-14;elide:Text.ElideRight;textFormat:Text.PlainText
                text:modelData.kind.toUpperCase()+"  "+modelData.label+(modelData.sessions.length?"  ·  "+modelData.sessions.join(", "):"")}
        }
        UiLabel {text:"Already saved, kept as they are ("+passwords.shown.kept.length+")";font.bold:true}
        ListView {
            objectName:"PasswordImportKept";Layout.fillWidth:true;Layout.preferredHeight:Math.min(contentHeight,120);clip:true
            model:passwords.shown.kept
            ScrollBar.vertical:ScrollBar {}
            delegate:UiLabel {required property var modelData;width:ListView.view.width-14;elide:Text.ElideRight;textFormat:Text.PlainText;color:AppStyle.Theme.color("#9aa2a6")
                text:modelData.kind.toUpperCase()+"  "+modelData.label}
        }
        UiLabel {Layout.fillWidth:true;visible:(passwords.shown.failed || []).length>0;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f08a7a")
            text:"The system vault refused "+(passwords.shown.failed || []).length+": "+(passwords.shown.failed || []).slice(0,3).map(f=>f[0]+" ("+f[1]+")").join("; ")}
        UiLabel {Layout.fillWidth:true;visible:passwords.problem.length>0;text:passwords.problem;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f08a7a")}
        RowLayout {
            Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {objectName:"PasswordImportRun";symbol:"import";visible:!passwords.done;enabled:!!passwords.seen && passwords.seen.added.length>0
                text:"Add "+(passwords.seen ? passwords.seen.added.length : 0)+" passwords";onClicked:passwords.run()}
            IconButton {symbol:"close";text:passwords.done?"Close":"Cancel";onClicked:passwords.close()}
        }
    }
}
