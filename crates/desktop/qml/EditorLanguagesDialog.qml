import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle
import LinXTerm.Text 1.0

// The person's own file of the editor's languages: what it holds changes LinXTerm's languages
// or adds others. It is only kept once it works.
UiDialog {
    id:dialog
    property var host
    property string message:""
    property bool failed:false
    property string kept:""
    readonly property alias content:area.text
    readonly property bool changed:area.text!==kept
    parent:Controls.Overlay.overlay;modal:true;anchors.centerIn:parent;width:Math.min(860,parent.width-40);height:Math.min(680,parent.height-40)
    title:"Editor languages";standardButtons:Dialog.NoButton;closePolicy:changed?Popup.NoAutoClose:Popup.CloseOnEscape
    function show(id){
        host.loadLanguages()
        const r=JSON.parse(host.manager.action("editor_languages_text","{}"))
        kept=r.ok?r.value:"";area.text=kept
        failed=!r.ok || !!host.languages.problem;message=!r.ok?r.error:host.languages.problem?"Not in use: "+host.languages.problem:""
        const at=host.languages.languages.findIndex(l=>l.id===id);from.currentIndex=Math.max(0,at)
        open()
    }
    function say(ok,text){failed=!ok;message=text;return ok}
    // The whole entry of a language put into the text, to be changed there.
    function insertCopy(){
        let own;try{own=JSON.parse(area.text)}catch(e){return say(false,"Put the text right first: "+e.message)}
        const source=host.languages.languages[from.currentIndex];if(!source)return false
        own.languages=own.languages || []
        if(own.languages.some(l=>l.id===source.id))return say(false,source.name+" is there already.")
        own.languages.push(source);area.text=JSON.stringify(own,null,2)+"\n"
        area.cursorPosition=Math.max(0,area.text.indexOf('"id": "'+source.id+'"'))
        return say(true,source.name+" as it is now. Fields you do not change can be taken out: they then follow LinXTerm's.")
    }
    function save(){
        // The core reads the file; only Qt knows whether it can use an expression.
        let own=null;try{own=JSON.parse(area.text)}catch(e){}
        for(const l of own && Array.isArray(own.languages)?own.languages:[])
            for(const p of (l.rules || []).map(r=>r.match).concat(l.indent?[l.indent.more_after,l.indent.less_after]:[])){
                const wrong=typeof p==="string"?check.problem(p):""
                if(wrong.length)return say(false,l.id+": \u201c"+p+"\u201d does not work: "+wrong)
            }
        const r=host.saveLanguages(area.text)
        if(!r.ok)return say(false,r.error)
        kept=area.text
        return say(true,"Saved. Files open in the editor follow it now.")
    }
    function restore(){area.text='{\n  "format": "linxterm-editor-languages",\n  "version": 1,\n  "auto_indent": true,\n  "colours": {},\n  "languages": []\n}\n';return say(true,"LinXTerm's languages alone. Save to keep that.")}
    SyntaxHighlight {id:check;document:area.textDocument;language:dialog.visible?dialog.host.languages.languages.find(l=>l.id==="json") || ({}):({});colours:dialog.host.languages.colours;light:AppStyle.Theme.isLight}
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:"LinXTerm finds a file's language by its name or first line. What you write here goes over LinXTerm's own languages: an entry with the id of one of them changes only the fields it names, and any other id adds a language. \u201clike\u201d starts one from another."}
        RowLayout {
            spacing:AppStyle.Density.gap
            UiLabel {text:"Start from"}
            UiComboBox {id:from;objectName:"EditorLanguagesFrom";Layout.preferredWidth:220;model:dialog.host?dialog.host.languages.languages.map(l=>l.name):[]}
            IconButton {objectName:"EditorLanguagesInsert";symbol:"copy";text:"Insert a copy";onClicked:dialog.insertCopy()}
            Item {Layout.fillWidth:true}
        }
        ScrollView {
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            TextArea {
                id:area;objectName:"EditorLanguagesText";textFormat:TextEdit.PlainText;selectByMouse:true;wrapMode:TextEdit.NoWrap;color:AppStyle.Theme.color("#dedede");selectionColor:AppStyle.Theme.color("#42637a");selectedTextColor:AppStyle.Theme.color("#ffffff")
                font.family:Qt.platform.os==="windows"?"Consolas":"DejaVu Sans Mono";font.pixelSize:AppStyle.Typography.px(12);padding:6;background:Rectangle {color:AppStyle.Theme.color("#151515")}
                Accessible.name:"The languages file"
            }
        }
        UiLabel {Layout.fillWidth:true;visible:text.length>0;wrapMode:Text.Wrap;textFormat:Text.PlainText;text:dialog.message;color:dialog.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")}
        UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideMiddle;text:dialog.host?"Kept in "+dialog.host.languages.path:"";font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
        RowLayout {
            Layout.alignment:Qt.AlignHCenter;spacing:AppStyle.Density.gap
            IconButton {objectName:"EditorLanguagesSave";symbol:"save";text:"Save";enabled:dialog.changed;onClicked:dialog.save()}
            IconButton {symbol:"refresh";text:"LinXTerm's own only";onClicked:dialog.restore()}
            IconButton {symbol:"close";text:dialog.changed?"Close without saving":"Close";onClicked:dialog.close()}
        }
    }
}
